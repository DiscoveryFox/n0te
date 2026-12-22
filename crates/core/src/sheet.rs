//! One sheet's content. Objects live in the map "objects", keyed by object id. A stroke is
//! immutable: one binary value (brush, bounds, encoded samples), so loading a sheet is a single
//! pass with no nested containers. Erasing deletes the key; recolouring or moving writes a new
//! value under the same key.

use std::sync::Mutex;

use loro::{Container, ContainerTrait, ExportMode, LoroDoc, LoroMap, LoroText, LoroValue, UndoManager, UpdateOptions, ValueOrContainer, VersionVector};

use crate::error::{Error, Result};
use crate::ids;
use crate::ink::{self, Brush, InkPoint, Rect};
use crate::plot::{LabelMode, LineStyle, Obj, Plot, PointStyle, Slider, Snap, Style};
use crate::scribble;
use crate::tape::{Tape, TapeObj};
use crate::turn::{Pivot, Turned};

// pkg2 Q: things from the web (sources, link cards, a web page's own source and text).
#[path = "sheet_web.rs"]
mod web;
pub use web::{Card, ExportParts, SOURCE_GAP, SOURCE_SIZE, SourceLine};

#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub id: String,
    pub brush: Brush,
    pub bounds: Rect,
    pub points: Vec<InkPoint>,
}

/// Typed text on a page: top-left (x, y) and width in page points, height follows the text.
/// Stored as a map in the objects map (`kind: "text"`, collaborative `text`), so two devices
/// typing in the same box merge character by character. Apps that predate text boxes skip it.
/// An image on a page: a blob (JPEG or PNG bytes in the library's blob store, synced like PDFs)
/// placed with its top-left at (x, y) and w × h page points. Apps that predate images skip it.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageObj {
    pub id: String,
    pub blob: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Turned about its middle (radians, clockwise; see [`crate::turn`]). Apps that predate it
    /// show the picture upright about the same middle.
    pub angle: f32,
}

impl ImageObj {
    /// Its box as it lies on the page.
    pub fn turned(&self) -> Turned {
        Turned::new(self.x, self.y, self.w, self.h, self.angle, Pivot::Center)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextBox {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// Font size in page points.
    pub size: f32,
    /// Markdown.
    pub text: String,
    /// Turned about its top-left corner (radians, clockwise; see [`crate::turn`]): typed upright,
    /// shown turned. Apps that predate it show it upright from the same corner.
    pub angle: f32,
}

impl TextBox {
    /// Its box as it lies on the page, `h` tall (the app's own height for its text; the core
    /// guesses one with [`TextBox::height`]).
    pub fn turned(&self, h: f32) -> Turned {
        Turned::new(self.x, self.y, self.w, h, self.angle, Pivot::TopLeft)
    }

    /// About how tall its text is (lines and their length at its size).
    pub fn height(&self) -> f32 {
        text_box_height(self)
    }
}

/// What sticks out of a page of a given size ([`Sheet::outside`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Outside {
    pub strokes: usize,
    pub images: usize,
    pub texts: usize,
}

impl Outside {
    pub fn is_empty(&self) -> bool {
        self.strokes + self.images + self.texts == 0
    }
    pub fn add(&mut self, o: Outside) {
        self.strokes += o.strokes;
        self.images += o.images;
        self.texts += o.texts;
    }
    /// "3 Striche, 1 Bild und 2 Textfelder" (empty when nothing sticks out).
    pub fn describe(&self) -> String {
        let n = |k: usize, one: &str, many: &str| match k {
            0 => None,
            1 => Some(format!("1 {one}")),
            k => Some(format!("{k} {many}")),
        };
        let parts: Vec<String> = [n(self.strokes, "Strich", "Striche"), n(self.images, "Bild", "Bilder"), n(self.texts, "Textfeld", "Textfelder")].into_iter().flatten().collect();
        match parts.len() {
            0 => String::new(),
            1 => parts[0].clone(),
            _ => format!("{} und {}", parts[..parts.len() - 1].join(", "), parts[parts.len() - 1]),
        }
    }
}

/// Id of the text page body when it is handed out as a [`TextBox`].
pub const BODY_ID: &str = "__body";

/// A point in a sheet's history ([`Sheet::version_mark`]).
#[derive(Debug, Clone, PartialEq)]
pub struct VersionMark(loro::Frontiers);

/// What changed on a sheet since a [`VersionMark`] ([`Sheet::changes_since`]).
#[derive(Debug, Default)]
pub struct Changes {
    /// Strokes added or changed, as they are now.
    pub strokes: Vec<Stroke>,
    /// Ids of objects removed (or no stroke any more). A deletion doesn't say what it took: a
    /// picture, text box, graph or tape deleted is named here only (not in `other`), so a view
    /// keeping what it read checks these ids against its pictures and boxes too.
    pub gone: Vec<String>,
    /// Something besides strokes changed.
    pub other: bool,
}

pub struct Sheet {
    doc: LoroDoc,
    objects: LoroMap,
    /// Undo/redo of this device's own edits only (a peer's edits are never undone here).
    undo: Mutex<UndoManager>,
    /// Opened from a library with its own peer id: held until dropped (see `store::PeerLease`).
    pub(crate) lease: Option<crate::store::PeerLease>,
    /// The hash of the file contents this copy last read or wrote: a file still holding exactly
    /// that has nothing new to merge (see `Library::save_sheet`).
    seen: Mutex<Option<blake3::Hash>>,
}

const STROKE_V1: u8 = 1;

impl Sheet {
    pub fn create(peer: u64) -> Result<Self> {
        Self::from_doc(LoroDoc::new(), peer)
    }

    pub fn load(peer: u64, snapshot: &[u8]) -> Result<Self> {
        let doc = LoroDoc::new();
        doc.import(snapshot)?;
        Self::from_doc(doc, peer)
    }

    fn from_doc(doc: LoroDoc, peer: u64) -> Result<Self> {
        doc.set_peer_id(peer)?;
        let objects = doc.get_map("objects");
        let mut undo = UndoManager::new(&doc);
        undo.set_merge_interval(0); // every committed edit (stroke, erase gesture, lasso move) is one step
        undo.set_max_undo_steps(500);
        // What the handwriting recogniser writes is no edit of the user's: undo skips it.
        undo.add_exclude_origin_prefix(INDEX_ORIGIN);
        // A page turned is undone in the app's timeline by turning it back (with the page's size
        // in the notebook): the sheet's own undo leaves it alone.
        undo.add_exclude_origin_prefix(TURN_ORIGIN);
        // A web page's picture of itself, taken now and then: no edit of the user's either.
        undo.add_exclude_origin_prefix(WEB_ORIGIN);
        // The video time strokes remember, and a video's picture renewed: not the user's edits.
        undo.add_exclude_origin_prefix(VIDEO_ORIGIN);
        Ok(Sheet { doc, objects, undo: Mutex::new(undo), lease: None, seen: Mutex::new(None) })
    }

    fn um(&self) -> std::sync::MutexGuard<'_, UndoManager> {
        self.undo.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Undoes this device's last edit on the sheet. Returns whether anything changed.
    pub fn undo(&self) -> Result<bool> {
        Ok(self.um().undo()?)
    }
    pub fn redo(&self) -> Result<bool> {
        Ok(self.um().redo()?)
    }
    pub fn can_undo(&self) -> bool {
        self.um().can_undo()
    }
    pub fn can_redo(&self) -> bool {
        self.um().can_redo()
    }

    /// Ids of strokes within `radius` of (x, y) (eraser), measured to the stroke's centre line
    /// plus half its width; a filled area also when (x, y) is inside it (its outline lies under
    /// the ink around it, so only its inside can be reached).
    pub fn hit_test(&self, x: f32, y: f32, radius: f32) -> Vec<String> {
        let area = Rect::new(x - radius, y - radius, x + radius, y + radius);
        self.strokes_in(Some(area))
            .into_iter()
            .filter(|s| {
                let r = radius + s.brush.width * 0.5;
                match s.points.len() {
                    0 => false,
                    1 => (s.points[0].x - x).hypot(s.points[0].y - y) <= r,
                    _ => s.points.windows(2).any(|w| seg_dist(x, y, w[0].x, w[0].y, w[1].x, w[1].y) <= r) || inside_fill(s, x, y),
                }
            })
            .map(|s| s.id)
            .collect()
    }

    /// Ids of strokes the lasso (closed polygon, x,y pairs) encloses ([`lasso_takes`]).
    pub fn lasso(&self, polygon: &[f32]) -> Vec<String> {
        if polygon.len() < 6 {
            return Vec::new();
        }
        let mut bb = Rect::EMPTY;
        for xy in polygon.chunks_exact(2) {
            bb = bb.include(xy[0], xy[1]);
        }
        self.strokes_in(Some(bb))
            .into_iter()
            .filter(|s| lasso_takes(&s.points, polygon))
            .map(|s| s.id)
            .collect()
    }

    /// What a lasso (closed polygon, x,y pairs) takes that isn't a stroke: pictures and text
    /// boxes whose middle lies inside, tapes whose middle does, graphs mostly inside (their
    /// middle and three corners: circling a label written on one takes the label, not the
    /// graph). Text boxes are as tall as [`TextBox::height`] guesses.
    pub fn lasso_objects(&self, polygon: &[f32]) -> Vec<String> {
        if polygon.len() < 6 {
            return Vec::new();
        }
        let inside = |(x, y): (f32, f32)| point_in_polygon(x, y, polygon);
        let mut out = Vec::new();
        for i in self.images() {
            if inside(i.turned().middle()) {
                out.push(i.id);
            }
        }
        for p in self.plots() {
            let t = p.turned();
            if inside(t.middle()) && t.corners().into_iter().filter(|&c| inside(c)).count() >= 3 {
                out.push(p.id);
            }
        }
        for t in self.text_boxes() {
            if inside(t.turned(self.box_height(&t)).middle()) {
                out.push(t.id);
            }
        }
        for t in self.tapes() {
            if inside(((t.tape.x0 + t.tape.x1) / 2.0, (t.tape.y0 + t.tape.y1) / 2.0)) {
                out.push(t.id);
            }
        }
        out
    }

    /// Everything a lasso takes: strokes ([`Sheet::lasso`]) and the rest ([`Sheet::lasso_objects`]).
    pub fn lasso_all(&self, polygon: &[f32]) -> Vec<String> {
        let mut ids = self.lasso(polygon);
        ids.extend(self.lasso_objects(polygon));
        ids
    }

    /// The box around the objects `ids` as they lie on the page (strokes with their width,
    /// turned boxes as turned; text boxes as tall as [`TextBox::height`] guesses). Empty when
    /// none of them is here.
    pub fn bounds_of(&self, ids: &[String]) -> Rect {
        let want: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
        let mut r = Rect::EMPTY;
        self.objects.for_each(|k, v| {
            if want.contains(k)
                && let ValueOrContainer::Value(LoroValue::Binary(b)) = v
                && let Some(bb) = stroke_bounds(&b)
            {
                r = r.union(&bb);
            }
        });
        for i in self.images().into_iter().filter(|i| want.contains(i.id.as_str())) {
            r = r.union(&i.turned().bounds());
        }
        for p in self.plots().into_iter().filter(|p| want.contains(p.id.as_str())) {
            r = r.union(&p.turned().bounds());
        }
        for t in self.text_boxes().into_iter().filter(|t| want.contains(t.id.as_str())) {
            r = r.union(&t.turned(self.box_height(&t)).bounds());
        }
        for t in self.tapes().into_iter().filter(|t| want.contains(t.id.as_str())) {
            r = r.union(&t.tape.bounds());
        }
        r
    }

    /// Turns everything on a `w` × `h` page by `q` quarter turns clockwise, as the page itself
    /// turns ([`crate::turn::page_point`]; the page is `h` × `w` after an odd `q`): strokes and
    /// fills, tapes, pictures, graphs and text boxes. Headings and what the handwriting says follow
    /// their strokes. A text page's body flows anew in the new width. It is no step of the sheet's
    /// undo ([`Sheet::undo`] skips it, as it skips what the recogniser writes): the app undoes a
    /// turn by turning back, together with the page's size, so taking back a stroke drawn before
    /// still takes back that stroke.
    pub fn turn_page(&self, q: u8, w: f32, h: f32) -> Result<usize> {
        let q = q % 4;
        if q == 0 {
            return Ok(0);
        }
        if !(w.is_finite() && h.is_finite()) {
            return Err(Error::Invalid("bad page size".into()));
        }
        let at = |x: f32, y: f32| crate::turn::page_point(q, w, h, x, y);
        let mut n = 0;
        let mut strokes = Vec::new();
        self.objects.for_each(|k, v| {
            if let ValueOrContainer::Value(LoroValue::Binary(b)) = v
                && known(&b)
            {
                strokes.push(k.to_string());
            }
        });
        for id in &strokes {
            if let Some(mut s) = self.stroke(id)? {
                for p in &mut s.points {
                    (p.x, p.y) = at(p.x, p.y);
                }
                self.objects.insert(id, LoroValue::Binary(encode_stroke(&s.brush, &s.points).into()))?;
                n += 1;
            }
        }
        for t in self.tapes() {
            if let Some(m) = self.tape_map(&t.id) {
                let ((x0, y0), (x1, y1)) = (at(t.tape.x0, t.tape.y0), at(t.tape.x1, t.tape.y1));
                write_tape(&m, &Tape { x0, y0, x1, y1, ..t.tape })?;
                n += 1;
            }
        }
        let ids: Vec<String> = self.images().into_iter().map(|i| i.id).chain(self.plots().into_iter().map(|p| p.id)).collect();
        for id in ids {
            if let Some(m) = self.boxed_map(&id) {
                write_turned(&m, &boxed_turned(&m).page_turned(q, w, h))?;
                n += 1;
            }
        }
        for tb in self.text_boxes() {
            if let Some(m) = self.text_map(&tb.id) {
                let t = tb.turned(self.box_height(&tb)).page_turned(q, w, h);
                m.insert("x", t.x as f64)?;
                m.insert("y", t.y as f64)?;
                set_angle(&m, t.angle)?;
                n += 1;
            }
        }
        self.doc.set_next_commit_origin(TURN_ORIGIN);
        self.doc.commit();
        Ok(n)
    }

    /// Adds a finished stroke; returns its id.
    pub fn add_stroke(&self, brush: Brush, points: &[InkPoint]) -> Result<String> {
        if !points.iter().any(sample_ok) {
            return Err(Error::Invalid("empty stroke".into()));
        }
        let id = ids::new_id(self.doc.peer_id());
        self.objects.insert(&id, LoroValue::Binary(encode_stroke(&brush, points).into()))?;
        self.doc.commit();
        Ok(id)
    }

    /// Adds several strokes as one edit (one undo step): paste, moving strokes between sheets.
    pub fn add_strokes(&self, items: &[(Brush, Vec<InkPoint>)]) -> Result<Vec<String>> {
        let mut out = Vec::with_capacity(items.len());
        for (brush, points) in items {
            if !points.iter().any(sample_ok) {
                continue;
            }
            let id = ids::new_id(self.doc.peer_id());
            self.objects.insert(&id, LoroValue::Binary(encode_stroke(brush, points).into()))?;
            out.push(id);
        }
        self.doc.commit();
        Ok(out)
    }

    /// Ids of strokes the path (x, y pairs) passes within `radius` of (scribble-to-delete).
    pub fn hit_path(&self, path: &[(f32, f32)], radius: f32) -> Vec<String> {
        let Some(area) = path_bounds(path, radius) else { return Vec::new() };
        self.strokes_in(Some(area))
            .into_iter()
            .filter(|s| {
                let r = radius + s.brush.width * 0.5;
                s.points.iter().any(|p| dist_to_path(p.x, p.y, path) <= r)
            })
            .map(|s| s.id)
            .collect()
    }

    /// Area eraser: removes only the parts of strokes under the eraser path (x, y, radius per
    /// point: the tip may grow with speed); a stroke cut in the middle becomes two. One edit
    /// (one undo step). Returns how many strokes changed.
    pub fn erase_area(&self, path: &[(f32, f32, f32)]) -> Result<usize> {
        let rmax = path.iter().map(|p| p.2).fold(0.0f32, f32::max);
        let xy: Vec<(f32, f32)> = path.iter().map(|p| (p.0, p.1)).collect();
        let Some(area) = path_bounds(&xy, rmax) else { return Ok(0) };
        let mut changed = 0;
        for s in self.strokes_in(Some(area)) {
            // A filled area gets a hole where the eraser went (the stroke eraser takes it whole):
            // what remains of it, one fill per piece.
            if s.brush.base_kind() == ink::KIND_FILL {
                let poly: Vec<(f32, f32)> = s.points.iter().map(|p| (p.x, p.y)).collect();
                if let Some(pieces) = crate::fill::cut(&poly, path) {
                    changed += 1;
                    self.objects.delete(&s.id)?;
                    for piece in pieces {
                        let pts: Vec<InkPoint> = piece.into_iter().map(|(x, y)| InkPoint { x, y, pressure: 0.5, t_ms: 0 }).collect();
                        let id = ids::new_id(self.doc.peer_id());
                        self.objects.insert(&id, LoroValue::Binary(encode_stroke(&s.brush, &pts).into()))?;
                    }
                }
                continue;
            }
            let Some(runs) = cut_stroke(&s.points, s.brush.width, path) else { continue };
            changed += 1;
            self.objects.delete(&s.id)?;
            for run in runs {
                let id = ids::new_id(self.doc.peer_id());
                self.objects.insert(&id, LoroValue::Binary(encode_stroke(&s.brush, &run).into()))?;
            }
        }
        self.doc.commit();
        Ok(changed)
    }

    /// What a scribble over `area` could cover ([`scribble::judge`]): strokes by their
    /// samples, pictures and graphs as boxes.
    pub fn scribble_targets(&self, area: Rect) -> Vec<scribble::Target> {
        let mut out: Vec<scribble::Target> = self
            .strokes_in(Some(area))
            .iter()
            .map(|s| if s.brush.base_kind() == ink::KIND_FILL { scribble::Target::boxed(s.id.clone(), s.bounds) } else { scribble::Target::stroke(s.id.clone(), &s.points, s.brush.width) })
            .collect();
        let boxes = self.images().into_iter().map(|i| (i.turned().bounds(), i.id)).chain(self.plots().into_iter().map(|p| (p.turned().bounds(), p.id)));
        for (r, id) in boxes {
            if r.intersects(&area) {
                out.push(scribble::Target::boxed(id, r));
            }
        }
        out
    }

    /// Scribbling out, as [`scribble::judge`] decided: removes what it deletes and cuts the
    /// covered piece out of longer strokes, as one edit (one undo step). How many objects
    /// changed.
    pub fn scribble_out(&self, v: &scribble::Verdict) -> Result<usize> {
        let mut changed = 0;
        for id in &v.delete {
            if self.objects.get(id).is_some() {
                self.objects.delete(id)?;
                changed += 1;
            }
        }
        for id in &v.cut {
            let Some(s) = self.stroke(id)? else { continue };
            let Some(runs) = cut_stroke(&s.points, s.brush.width, &v.path) else { continue };
            self.objects.delete(&s.id)?;
            changed += 1;
            for run in runs {
                let id = ids::new_id(self.doc.peer_id());
                self.objects.insert(&id, LoroValue::Binary(encode_stroke(&s.brush, &run).into()))?;
            }
        }
        self.doc.commit();
        Ok(changed)
    }

    /// Adds a text box; returns its id.
    pub fn add_text_box(&self, x: f32, y: f32, w: f32, size: f32, text: &str) -> Result<String> {
        let id = ids::new_id(self.doc.peer_id());
        let m = self.objects.insert_container(&id, LoroMap::new())?;
        m.insert("kind", "text")?;
        m.insert("x", x as f64)?;
        m.insert("y", y as f64)?;
        m.insert("w", w.max(20.0) as f64)?;
        m.insert("size", size.clamp(4.0, 200.0) as f64)?;
        let t = m.insert_container("text", LoroText::new())?;
        t.insert(0, text)?;
        self.doc.commit();
        Ok(id)
    }

    /// Places an image (a stored blob) on the page; returns its object id.
    pub fn add_image(&self, blob: &str, x: f32, y: f32, w: f32, h: f32) -> Result<String> {
        let (id, _) = self.insert_image(blob, x, y, w, h)?;
        self.doc.commit();
        Ok(id)
    }

    /// A new picture's map (not committed yet).
    fn insert_image(&self, blob: &str, x: f32, y: f32, w: f32, h: f32) -> Result<(String, LoroMap)> {
        if !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()) {
            return Err(Error::Invalid("image size must be positive".into()));
        }
        let id = ids::new_id(self.doc.peer_id());
        let m = self.objects.insert_container(&id, LoroMap::new())?;
        m.insert("kind", "image")?;
        m.insert("blob", blob)?;
        // Stacking: the newest image lies on top (milliseconds since 1970).
        let z = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0);
        m.insert("z", z)?;
        for (k, v) in [("x", x), ("y", y), ("w", w), ("h", h)] {
            m.insert(k, v as f64)?;
        }
        Ok((id, m))
    }

    /// The page's images, bottom to top (the newest last).
    pub fn images(&self) -> Vec<ImageObj> {
        let mut out = Vec::new();
        let mut z: Vec<f64> = Vec::new();
        self.objects.for_each(|k, v| {
            if let ValueOrContainer::Container(Container::Map(m)) = v
                && k != WEB_SNAPSHOT_ID
                && map_str(&m, "kind").as_deref() == Some("image")
                && let Some(blob) = map_str(&m, "blob")
            {
                let f = |key: &str| map_f64(&m, key).unwrap_or(0.0) as f32;
                out.push(ImageObj { id: k.to_string(), blob, x: f("x"), y: f("y"), w: f("w"), h: f("h"), angle: crate::turn::norm(f("angle")) });
                z.push(map_f64(&m, "z").unwrap_or(0.0));
            }
        });
        let mut order: Vec<usize> = (0..out.len()).collect();
        order.sort_by(|&a, &b| z[a].total_cmp(&z[b]).then(out[a].id.cmp(&out[b].id)));
        order.into_iter().map(|i| out[i].clone()).collect()
    }

    /// Moves or resizes an image.
    pub fn place_image(&self, id: &str, x: f32, y: f32, w: f32, h: f32) -> Result<()> {
        let Some(m) = self.image_map(id) else { return Err(Error::NotFound(format!("image {id}"))) };
        for (k, v) in [("x", x), ("y", y), ("w", w.max(1.0)), ("h", h.max(1.0))] {
            m.insert(k, v as f64)?;
        }
        self.doc.commit();
        Ok(())
    }

    fn image_map(&self, id: &str) -> Option<LoroMap> {
        if id == WEB_SNAPSHOT_ID {
            return None;
        }
        match self.objects.get(id) {
            Some(ValueOrContainer::Container(Container::Map(m))) if map_str(&m, "kind").as_deref() == Some("image") => Some(m),
            _ => None,
        }
    }

    // --- a live web page's picture -------------------------------------------------------------

    /// A live web page's last picture ([`crate::notebook::SheetSpec::web`]): what shows before the
    /// page has loaded, on devices without a web engine, in exports and outlines. Stored as a
    /// picture with the id [`WEB_SNAPSHOT_ID`] over the whole page, under everything else, so
    /// apps that predate web pages show (and export, and sync) it as an ordinary picture. Not
    /// among [`Sheet::images`]: nothing selects, moves or erases it.
    pub fn web_snapshot(&self) -> Option<ImageObj> {
        let m = match self.objects.get(WEB_SNAPSHOT_ID) {
            Some(ValueOrContainer::Container(Container::Map(m))) => m,
            _ => return None,
        };
        let blob = map_str(&m, "blob").filter(|b| !b.is_empty())?;
        let f = |key: &str| map_f64(&m, key).unwrap_or(0.0) as f32;
        let (w, h) = (f("w"), f("h"));
        (w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()).then(|| ImageObj { id: WEB_SNAPSHOT_ID.to_string(), blob, x: 0.0, y: 0.0, w, h, angle: 0.0 })
    }

    /// Puts `blob` (a JPEG of the page, see [`crate::webpage`]) as the web page's picture over
    /// the whole `w` × `h` page; the same picture again changes nothing (false). Not an edit of
    /// the user's: undo leaves it alone.
    pub fn set_web_snapshot(&self, blob: &str, w: f32, h: f32) -> Result<bool> {
        if blob.is_empty() || !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()) {
            return Err(Error::Invalid("web snapshot: blob and size".into()));
        }
        if self.web_snapshot().is_some_and(|i| i.blob == blob && i.w == w && i.h == h) {
            return Ok(false);
        }
        // (A map like every picture's: two devices putting one at once, the last one stays.)
        let m = match self.objects.get(WEB_SNAPSHOT_ID) {
            Some(ValueOrContainer::Container(Container::Map(m))) => m,
            _ => self.objects.insert_container(WEB_SNAPSHOT_ID, LoroMap::new())?,
        };
        m.insert("kind", "image")?;
        m.insert("blob", blob)?;
        // Under every other picture (older apps stack pictures by "z").
        m.insert("z", 0.0)?;
        for (k, v) in [("x", 0.0), ("y", 0.0), ("w", w), ("h", h)] {
            m.insert(k, v as f64)?;
        }
        self.doc.set_next_commit_origin(WEB_ORIGIN);
        self.doc.commit();
        Ok(true)
    }

    /// "Als Bild festhalten": the web page's last picture becomes an ordinary picture of the page
    /// (selectable, under the ink); its id, or None without a picture. An edit like any other
    /// (undo takes it back).
    pub fn freeze_web_snapshot(&self) -> Result<Option<String>> {
        let Some(snap) = self.web_snapshot() else { return Ok(None) };
        self.objects.delete(WEB_SNAPSHOT_ID)?;
        let id = ids::new_id(self.doc.peer_id());
        let m = self.objects.insert_container(&id, LoroMap::new())?;
        m.insert("kind", "image")?;
        m.insert("blob", snap.blob.as_str())?;
        // Under the pictures put on it (they were on top of it already).
        m.insert("z", 0.0)?;
        for (k, v) in [("x", 0.0), ("y", 0.0), ("w", snap.w), ("h", snap.h)] {
            m.insert(k, v as f64)?;
        }
        self.doc.commit();
        Ok(Some(id))
    }

    /// The pictures an export draws: a web page's picture first (under the rest), then
    /// [`Sheet::images`].
    pub fn images_with_web(&self) -> Vec<ImageObj> {
        self.web_snapshot().into_iter().chain(self.images()).collect()
    }

    // --- video notes (see crate::video) -------------------------------------------------------

    /// A timestamp chip for video `video` at `t` (s) with its top left at (`x`, `y`): a text box
    /// ([`crate::video::chip_box`], [`crate::video::chip_text`]: a link to `link` at that time,
    /// what apps without video notes show) that also says `video` and `t`. Its id.
    pub fn add_video_chip(&self, x: f32, y: f32, video: &str, t: f64, link: Option<&str>) -> Result<String> {
        if video.is_empty() || !t.is_finite() || !x.is_finite() || !y.is_finite() {
            return Err(Error::Invalid("video chip: video and time".into()));
        }
        let t = t.clamp(0.0, crate::video::MAX_TIME);
        let (w, _) = crate::video::chip_box(t);
        let id = ids::new_id(self.doc.peer_id());
        let m = self.objects.insert_container(&id, LoroMap::new())?;
        m.insert("kind", "text")?;
        m.insert("x", x as f64)?;
        m.insert("y", y as f64)?;
        m.insert("w", w as f64)?;
        m.insert("size", crate::video::CHIP_SIZE as f64)?;
        m.insert("video", video)?;
        m.insert("t", (t * 10.0).round() / 10.0)?;
        let text = m.insert_container("text", LoroText::new())?;
        text.insert(0, &crate::video::chip_text(t, link))?;
        self.doc.commit();
        Ok(id)
    }

    /// A picture of video `video` placed like [`Sheet::add_image`]: a still at `t` (s), or with
    /// `frame` the video itself on the page (a video page's top; its picture stands in for it
    /// in exports, outlines and older apps). Its id.
    #[allow(clippy::too_many_arguments)]
    pub fn add_video_picture(&self, blob: &str, x: f32, y: f32, w: f32, h: f32, video: &str, t: f64, frame: bool) -> Result<String> {
        if video.is_empty() || !t.is_finite() {
            return Err(Error::Invalid("video picture: video and time".into()));
        }
        let (id, m) = self.insert_image(blob, x, y, w, h)?;
        m.insert("video", video)?;
        m.insert("t", (t.clamp(0.0, crate::video::MAX_TIME) * 10.0).round() / 10.0)?;
        if frame {
            m.insert("frame", true)?;
        }
        // One step with the picture (undo takes both).
        self.doc.commit();
        Ok(id)
    }

    /// A video frame's picture renewed (`blob`: the poster, or where it was watched last). Not
    /// the user's edit: undo leaves it alone.
    pub fn set_video_picture(&self, id: &str, blob: &str) -> Result<()> {
        let Some(m) = self.image_map(id) else { return Err(Error::NotFound(format!("image {id}"))) };
        if blob.is_empty() || map_str(&m, "blob").as_deref() == Some(blob) {
            return Ok(());
        }
        m.insert("blob", blob)?;
        self.doc.set_next_commit_origin(VIDEO_ORIGIN);
        self.doc.commit();
        Ok(())
    }

    /// The page's objects that point into a video (chips, stills, frames), top to bottom.
    pub fn video_refs(&self) -> Vec<crate::video::VideoRef> {
        use crate::video::{RefKind, VideoRef};
        let mut out: Vec<(f64, VideoRef)> = Vec::new();
        self.objects.for_each(|k, v| {
            if let ValueOrContainer::Container(Container::Map(m)) = v
                && k != WEB_SNAPSHOT_ID
                && let Some(video) = map_str(&m, "video").filter(|v| !v.is_empty())
            {
                let kind = match map_str(&m, "kind").as_deref() {
                    Some("text") => RefKind::Chip,
                    Some("image") if map_bool(&m, "frame") == Some(true) => RefKind::Frame,
                    Some("image") => RefKind::Still,
                    _ => return,
                };
                let t = map_f64(&m, "t").filter(|t| t.is_finite()).unwrap_or(0.0).clamp(0.0, crate::video::MAX_TIME);
                out.push((map_f64(&m, "y").unwrap_or(0.0), VideoRef { id: k.to_string(), video, t, kind }));
            }
        });
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
        out.into_iter().map(|(_, r)| r).collect()
    }

    fn times_map(&self) -> LoroMap {
        self.doc.get_map("vtime")
    }

    /// Strokes written while video `video` ran remember its time (s) then (stroke id, time): "Schrift
    /// läuft mit dem Video". Kept beside the strokes (they don't change); not an edit of the
    /// user's (undo leaves it alone).
    pub fn set_stroke_times(&self, video: &str, times: &[(String, f64)]) -> Result<()> {
        if video.is_empty() || times.is_empty() {
            return Ok(());
        }
        let m = self.times_map();
        for (id, t) in times {
            if t.is_finite() && !id.is_empty() {
                m.insert(id, format!("{video}{SEP_FIELD}{}", (t.clamp(0.0, crate::video::MAX_TIME) * 10.0).round() / 10.0))?;
            }
        }
        self.doc.set_next_commit_origin(VIDEO_ORIGIN);
        self.doc.commit();
        Ok(())
    }

    /// Adds a finished stroke written at `at` (video id, its time in s) when a video ran: the
    /// stroke as [`Sheet::add_stroke`] with its time beside it, one undo step. Its id.
    pub fn add_stroke_at(&self, brush: Brush, points: &[InkPoint], at: Option<(&str, f64)>) -> Result<String> {
        let Some((video, t)) = at.filter(|(v, t)| !v.is_empty() && t.is_finite()) else { return self.add_stroke(brush, points) };
        if !points.iter().any(sample_ok) {
            return Err(Error::Invalid("empty stroke".into()));
        }
        let id = ids::new_id(self.doc.peer_id());
        self.objects.insert(&id, LoroValue::Binary(encode_stroke(&brush, points).into()))?;
        self.times_map().insert(&id, format!("{video}{SEP_FIELD}{}", (t.clamp(0.0, crate::video::MAX_TIME) * 10.0).round() / 10.0))?;
        // One step: undo takes the stroke with its time.
        self.doc.commit();
        Ok(id)
    }

    /// The video times of the page's strokes still on it: stroke id → (video id, time in s).
    pub fn stroke_times(&self) -> std::collections::HashMap<String, (String, f64)> {
        let mut out = std::collections::HashMap::new();
        self.times_map().for_each(|k, v| {
            if let ValueOrContainer::Value(LoroValue::String(s)) = v
                && let Some((video, t)) = s.split_once(SEP_FIELD)
                && let Ok(t) = t.parse::<f64>()
                && t.is_finite()
                && matches!(self.objects.get(k), Some(ValueOrContainer::Value(LoroValue::Binary(_))))
            {
                out.insert(k.to_string(), (video.to_string(), t.clamp(0.0, crate::video::MAX_TIME)));
            }
        });
        out
    }

    /// The earliest video time among `ids` (strokes with one, or chips and stills): where "▶ zur
    /// Videostelle" goes. (video id, time).
    pub fn video_time_of(&self, ids: &[String]) -> Option<(String, f64)> {
        let times = self.stroke_times();
        let refs = self.video_refs();
        let mut best: Option<(String, f64)> = None;
        for id in ids {
            let at = times.get(id).cloned().or_else(|| refs.iter().find(|r| &r.id == id && r.kind != crate::video::RefKind::Frame).map(|r| (r.video.clone(), r.t)));
            if let Some((v, t)) = at
                && best.as_ref().is_none_or(|b| t < b.1)
            {
                best = Some((v, t));
            }
        }
        best
    }

    // --- masking tape ------------------------------------------------------------------------

    /// Lays a masking tape over the page (see [`crate::tape`]); returns its id. Apps that
    /// predate tapes skip it.
    pub fn add_tape(&self, t: &Tape) -> Result<String> {
        if ![t.x0, t.y0, t.x1, t.y1, t.w].iter().all(|v| v.is_finite()) || t.w <= 0.0 {
            return Err(Error::Invalid("tape: bad band".into()));
        }
        let id = ids::new_id(self.doc.peer_id());
        let m = self.objects.insert_container(&id, LoroMap::new())?;
        m.insert("kind", "tape")?;
        let z = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0);
        m.insert("z", z)?;
        write_tape(&m, t)?;
        self.doc.commit();
        Ok(id)
    }

    /// The page's tapes, bottom to top (the newest last).
    pub fn tapes(&self) -> Vec<TapeObj> {
        let mut out: Vec<(f64, TapeObj)> = Vec::new();
        self.objects.for_each(|k, v| {
            if let ValueOrContainer::Container(Container::Map(m)) = v
                && map_str(&m, "kind").as_deref() == Some("tape")
            {
                let f = |key: &str| map_f64(&m, key).unwrap_or(0.0) as f32;
                let color = map_f64(&m, "color").map_or(0xFFB8C4D6, |c| c as i64 as u32);
                let tape = Tape { x0: f("x0"), y0: f("y0"), x1: f("x1"), y1: f("y1"), w: f("w"), color };
                out.push((map_f64(&m, "z").unwrap_or(0.0), TapeObj { id: k.to_string(), tape }));
            }
        });
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
        out.into_iter().map(|(_, t)| t).collect()
    }

    /// The topmost tape at (x, y) (`tol` page points around counted in).
    pub fn tape_at(&self, x: f32, y: f32, tol: f32) -> Option<String> {
        self.tapes().into_iter().rev().find(|t| t.tape.contains(x, y, tol)).map(|t| t.id)
    }

    /// The tapes an eraser path touches (x, y, radius per dab).
    pub fn tapes_on(&self, path: &[(f32, f32, f32)]) -> Vec<String> {
        self.tapes().into_iter().filter(|t| path.iter().any(|&(x, y, r)| t.tape.touches(x, y, r))).map(|t| t.id).collect()
    }

    fn tape_map(&self, id: &str) -> Option<LoroMap> {
        match self.objects.get(id) {
            Some(ValueOrContainer::Container(Container::Map(m))) if map_str(&m, "kind").as_deref() == Some("tape") => Some(m),
            _ => None,
        }
    }

    /// An image's or a plot's map: the objects that are a box on the page.
    fn boxed_map(&self, id: &str) -> Option<LoroMap> {
        if id == WEB_SNAPSHOT_ID {
            return None;
        }
        match self.objects.get(id) {
            Some(ValueOrContainer::Container(Container::Map(m))) if matches!(map_str(&m, "kind").as_deref(), Some("image") | Some("plot")) => Some(m),
            _ => None,
        }
    }

    fn plot_map(&self, id: &str) -> Option<LoroMap> {
        match self.objects.get(id) {
            Some(ValueOrContainer::Container(Container::Map(m))) if map_str(&m, "kind").as_deref() == Some("plot") => Some(m),
            _ => None,
        }
    }

    // --- plots ------------------------------------------------------------------------------

    /// Puts a coordinate system on the page (its `id` is ignored); returns its id. Apps that
    /// predate plots skip it.
    pub fn add_plot(&self, p: &Plot) -> Result<String> {
        if !p.is_valid() {
            return Err(Error::Invalid("plot: empty box or range".into()));
        }
        let id = ids::new_id(self.doc.peer_id());
        let m = self.objects.insert_container(&id, LoroMap::new())?;
        m.insert("kind", "plot")?;
        let z = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0);
        m.insert("z", z)?;
        write_plot(&m, p)?;
        set_angle(&m, p.angle)?;
        self.doc.commit();
        Ok(id)
    }

    /// Changes a plot (its box, ranges, functions …) in one step.
    pub fn set_plot(&self, p: &Plot) -> Result<()> {
        if !p.is_valid() {
            return Err(Error::Invalid("plot: empty box or range".into()));
        }
        let Some(m) = self.plot_map(&p.id) else { return Err(Error::NotFound(format!("plot {}", p.id))) };
        write_plot(&m, p)?;
        self.doc.commit();
        Ok(())
    }

    /// The page's plots, bottom to top.
    pub fn plots(&self) -> Vec<Plot> {
        let mut out: Vec<(f64, Plot)> = Vec::new();
        self.objects.for_each(|k, v| {
            if let ValueOrContainer::Container(Container::Map(m)) = v
                && map_str(&m, "kind").as_deref() == Some("plot")
            {
                out.push((map_f64(&m, "z").unwrap_or(0.0), read_plot(k, &m)));
            }
        });
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
        out.into_iter().map(|(_, p)| p).collect()
    }

    /// The plots drawn as ink (for the PDF export: the same look as on screen).
    pub fn plot_strokes(&self) -> Vec<Stroke> {
        self.plots()
            .iter()
            .flat_map(|p| crate::plot::render_turned(p))
            .map(|(brush, points)| Stroke { id: String::new(), bounds: bounds_of(&points, brush.width), brush, points })
            .collect()
    }

    fn text_map(&self, id: &str) -> Option<LoroMap> {
        match self.objects.get(id) {
            Some(ValueOrContainer::Container(Container::Map(m))) if map_str(&m, "kind").as_deref() == Some("text") => Some(m),
            _ => None,
        }
    }

    /// One text box by id.
    pub fn text_box(&self, id: &str) -> Option<TextBox> {
        self.text_map(id)?;
        self.text_boxes().into_iter().find(|t| t.id == id)
    }

    /// Replaces a text box's text (as a minimal edit, so concurrent typing elsewhere survives).
    pub fn set_text(&self, id: &str, text: &str) -> Result<()> {
        let m = self.text_map(id).ok_or_else(|| Error::NotFound(format!("text box {id}")))?;
        let t = match m.get("text") {
            Some(ValueOrContainer::Container(Container::Text(t))) => t,
            _ => m.insert_container("text", LoroText::new())?,
        };
        t.update(text, UpdateOptions::default()).map_err(|e| Error::Invalid(format!("{e:?}")))?;
        self.doc.commit();
        Ok(())
    }

    /// Moves / resizes a text box (any of position, width, font size).
    pub fn place_text_box(&self, id: &str, x: f32, y: f32, w: f32, size: f32) -> Result<()> {
        let m = self.text_map(id).ok_or_else(|| Error::NotFound(format!("text box {id}")))?;
        m.insert("x", x as f64)?;
        m.insert("y", y as f64)?;
        m.insert("w", w.max(20.0) as f64)?;
        m.insert("size", size.clamp(4.0, 200.0) as f64)?;
        self.doc.commit();
        Ok(())
    }

    /// A text page's body (Markdown); empty for other sheets.
    pub fn page_text(&self) -> String {
        self.doc.get_text("body").to_string()
    }

    /// Replaces a text page's body as a minimal edit (concurrent typing elsewhere survives).
    pub fn set_page_text(&self, markdown: &str) -> Result<()> {
        self.doc.get_text("body").update(markdown, UpdateOptions::default()).map_err(|e| Error::Invalid(format!("{e:?}")))?;
        self.doc.commit();
        Ok(())
    }

    /// Text boxes plus, for a text page with a body, the body as a box inside the page's
    /// margins (`page_width` points wide) — what a renderer or the PDF export draws.
    pub fn text_boxes_with_body(&self, page_width: f32) -> Vec<TextBox> {
        let mut out = self.text_boxes();
        let body = self.page_text();
        if !body.trim().is_empty() {
            out.insert(0, TextBox { id: BODY_ID.into(), x: 56.0, y: 64.0, w: (page_width - 112.0).max(100.0), size: 12.0, text: body, angle: 0.0 });
        }
        out
    }

    /// All text boxes, top to bottom.
    pub fn text_boxes(&self) -> Vec<TextBox> {
        let mut out = Vec::new();
        self.objects.for_each(|k, v| {
            if let ValueOrContainer::Container(Container::Map(m)) = v
                && map_str(&m, "kind").as_deref() == Some("text")
            {
                let f = |key: &str, d: f64| map_f64(&m, key).unwrap_or(d) as f32;
                let text = match m.get("text") {
                    Some(ValueOrContainer::Container(Container::Text(t))) => t.to_string(),
                    _ => String::new(),
                };
                out.push(TextBox { id: k.to_string(), x: f("x", 0.0), y: f("y", 0.0), w: f("w", 200.0), size: f("size", 14.0), text, angle: crate::turn::norm(f("angle", 0.0)) });
            }
        });
        out.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        out
    }

    /// Removes objects (erase, delete selection). Unknown ids are ignored.
    pub fn remove(&self, ids: &[String]) -> Result<()> {
        for id in ids {
            if self.objects.get(id).is_some() {
                self.objects.delete(id)?;
            }
        }
        self.doc.commit();
        Ok(())
    }

    /// Recolours strokes (lasso).
    pub fn recolor(&self, ids: &[String], color: u32) -> Result<()> {
        for id in ids {
            if let Some(mut s) = self.stroke(id)? {
                s.brush.color = color;
                self.objects.insert(id, LoroValue::Binary(encode_stroke(&s.brush, &s.points).into()))?;
            }
        }
        self.doc.commit();
        Ok(())
    }

    /// Gives pen strokes another line (ink DASH_*; pencils and markers stay solid), one step.
    pub fn set_dash(&self, ids: &[String], dash: u8) -> Result<()> {
        for id in ids {
            if let Some(mut s) = self.stroke(id)? {
                let b = s.brush.with_dash(dash);
                if b != s.brush {
                    s.brush = b;
                    self.objects.insert(id, LoroValue::Binary(encode_stroke(&s.brush, &s.points).into()))?;
                }
            }
        }
        self.doc.commit();
        Ok(())
    }

    /// Moves and scales strokes about (ox, oy) (lasso move/resize).
    pub fn transform(&self, ids: &[String], dx: f32, dy: f32, scale: f32, ox: f32, oy: f32) -> Result<()> {
        if !(scale.is_finite() && scale > 0.0) {
            return Err(Error::Invalid("scale must be positive".into()));
        }
        for id in ids {
            if let Some(m) = self.boxed_map(id) {
                // Images and plots move and scale with the selection.
                let f = |key: &str| map_f64(&m, key).unwrap_or(0.0) as f32;
                m.insert("x", (ox + (f("x") - ox) * scale + dx) as f64)?;
                m.insert("y", (oy + (f("y") - oy) * scale + dy) as f64)?;
                m.insert("w", (f("w") * scale) as f64)?;
                m.insert("h", (f("h") * scale) as f64)?;
                continue;
            }
            if let Some(m) = self.tape_map(id)
                && let Some(t) = self.tapes().into_iter().find(|t| t.id == *id)
            {
                let at = |x: f32, y: f32| (ox + (x - ox) * scale + dx, oy + (y - oy) * scale + dy);
                let ((x0, y0), (x1, y1)) = (at(t.tape.x0, t.tape.y0), at(t.tape.x1, t.tape.y1));
                write_tape(&m, &Tape { x0, y0, x1, y1, w: t.tape.w * scale, ..t.tape })?;
                continue;
            }
            if let Some(m) = self.text_map(id) {
                // A text box: its corner moves, its width and letters scale.
                let f = |key: &str, d: f64| map_f64(&m, key).unwrap_or(d) as f32;
                m.insert("x", (ox + (f("x", 0.0) - ox) * scale + dx) as f64)?;
                m.insert("y", (oy + (f("y", 0.0) - oy) * scale + dy) as f64)?;
                m.insert("w", (f("w", 200.0) * scale).max(20.0) as f64)?;
                m.insert("size", (f("size", 14.0) * scale).clamp(4.0, 200.0) as f64)?;
                continue;
            }
            if let Some(mut s) = self.stroke(id)? {
                for p in &mut s.points {
                    p.x = ox + (p.x - ox) * scale + dx;
                    p.y = oy + (p.y - oy) * scale + dy;
                }
                s.brush.width *= scale;
                self.objects.insert(id, LoroValue::Binary(encode_stroke(&s.brush, &s.points).into()))?;
            }
        }
        self.doc.commit();
        Ok(())
    }

    /// Stretches strokes and images about (ax, ay): across by `kx`, down by `ky` (a side of a
    /// selection dragged). The pen's width stays, so a stretched rectangle keeps its line.
    pub fn stretch(&self, ids: &[String], ax: f32, ay: f32, kx: f32, ky: f32) -> Result<()> {
        let ok = |k: f32| k.is_finite() && k.abs() > 1e-3;
        if !ok(kx) || !ok(ky) {
            return Err(Error::Invalid("bad stretch".into()));
        }
        for id in ids {
            if let Some(m) = self.boxed_map(id) {
                let t = boxed_turned(&m).stretched(ax, ay, kx, ky);
                write_turned(&m, &Turned { w: t.w.max(1.0), h: t.h.max(1.0), ..t })?;
                continue;
            }
            if let Some(m) = self.text_map(id)
                && let Some(tb) = self.text_box(id)
            {
                // Its corner moves, it gets as wide as its side stretched; the letters stay.
                let t = tb.turned(self.box_height(&tb)).stretched(ax, ay, kx, ky);
                m.insert("x", t.x as f64)?;
                m.insert("y", t.y as f64)?;
                m.insert("w", t.w.max(20.0) as f64)?;
                set_angle(&m, t.angle)?;
                continue;
            }
            if let Some(m) = self.tape_map(id)
                && let Some(t) = self.tapes().into_iter().find(|t| t.id == *id)
            {
                let at = |x: f32, y: f32| (ax + (x - ax) * kx, ay + (y - ay) * ky);
                let ((x0, y0), (x1, y1)) = (at(t.tape.x0, t.tape.y0), at(t.tape.x1, t.tape.y1));
                write_tape(&m, &Tape { x0, y0, x1, y1, ..t.tape })?;
                continue;
            }
            if let Some(mut s) = self.stroke(id)? {
                for p in &mut s.points {
                    p.x = ax + (p.x - ax) * kx;
                    p.y = ay + (p.y - ay) * ky;
                }
                self.objects.insert(id, LoroValue::Binary(encode_stroke(&s.brush, &s.points).into()))?;
            }
        }
        self.doc.commit();
        Ok(())
    }

    /// Turns and stretches what is selected about the anchor (ax, ay): every point p becomes
    /// a + (re + i·im)·(p − a) in complex terms (angle and length of (re, im) are the rotation
    /// and the stretch). Strokes and tapes turn through their points, keeping their width
    /// (dragging a line's end changes its length and angle, not its thickness); pictures, graphs
    /// and text boxes turn as a whole (their angle, see [`crate::turn`]).
    pub fn spin(&self, ids: &[String], ax: f32, ay: f32, re: f32, im: f32) -> Result<()> {
        if !(re.is_finite() && im.is_finite()) || re * re + im * im < 1e-6 {
            return Err(Error::Invalid("bad rotation".into()));
        }
        for id in ids {
            if let Some(m) = self.boxed_map(id) {
                write_turned(&m, &boxed_turned(&m).spun(ax, ay, re, im))?;
                continue;
            }
            if let Some(m) = self.text_map(id)
                && let Some(tb) = self.text_box(id)
            {
                let k = re.hypot(im);
                let t = tb.turned(self.box_height(&tb)).spun(ax, ay, re, im);
                m.insert("x", t.x as f64)?;
                m.insert("y", t.y as f64)?;
                if (k - 1.0).abs() > 1e-4 {
                    m.insert("w", (tb.w * k).max(20.0) as f64)?;
                    m.insert("size", (tb.size * k).clamp(4.0, 200.0) as f64)?;
                }
                set_angle(&m, t.angle)?;
                continue;
            }
            if let Some(m) = self.tape_map(id)
                && let Some(t) = self.tapes().into_iter().find(|t| t.id == *id)
            {
                let ((x0, y0), (x1, y1)) = (crate::turn::rotate(t.tape.x0, t.tape.y0, ax, ay, re, im), crate::turn::rotate(t.tape.x1, t.tape.y1, ax, ay, re, im));
                write_tape(&m, &Tape { x0, y0, x1, y1, ..t.tape })?;
                continue;
            }
            if let Some(mut s) = self.stroke(id)? {
                for p in &mut s.points {
                    let (dx, dy) = (p.x - ax, p.y - ay);
                    p.x = ax + re * dx - im * dy;
                    p.y = ay + im * dx + re * dy;
                }
                self.objects.insert(id, LoroValue::Binary(encode_stroke(&s.brush, &s.points).into()))?;
            }
        }
        self.doc.commit();
        Ok(())
    }

    pub fn stroke(&self, id: &str) -> Result<Option<Stroke>> {
        match self.objects.get(id) {
            Some(ValueOrContainer::Value(LoroValue::Binary(b))) => decode_stroke(id, &b).map(Some),
            _ => Ok(None),
        }
    }

    /// All strokes (undecodable entries from a newer app version are skipped).
    pub fn strokes(&self) -> Vec<Stroke> {
        self.strokes_in(None)
    }

    /// Where the sheet's history stands now: ask [`Sheet::changes_since`] later what changed.
    pub fn version_mark(&self) -> VersionMark {
        VersionMark(self.doc.state_frontiers())
    }

    /// What changed since `mark` (taken from this sheet or another copy of it): the strokes
    /// added or changed (decoded), the objects gone, and whether anything else changed (text
    /// boxes, pictures, coordinate systems, the page's text, what the handwriting says). None
    /// when that can't be told (`mark` is from a history this copy doesn't have): read it all.
    /// Costs what changed, not what the sheet holds: a view that keeps the strokes it read
    /// follows an edit on a page with a million samples at once.
    pub fn changes_since(&self, mark: &VersionMark) -> Option<Changes> {
        let now = self.doc.state_frontiers();
        let mut c = Changes::default();
        if now == mark.0 {
            return Some(c);
        }
        let diff = self.doc.diff(&mark.0, &now).ok()?;
        let objects = self.objects.id();
        for (cid, d) in diff.iter() {
            if *cid != objects {
                c.other = true;
                continue;
            }
            let loro::event::Diff::Map(m) = d else { return None };
            for (k, v) in &m.updated {
                match v {
                    Some(ValueOrContainer::Value(LoroValue::Binary(b))) if known(b) => match decode_stroke(k, b) {
                        Ok(s) => c.strokes.push(s),
                        Err(_) => c.gone.push(k.to_string()),
                    },
                    Some(ValueOrContainer::Container(_)) => {
                        c.other = true;
                        c.gone.push(k.to_string());
                    }
                    _ => c.gone.push(k.to_string()),
                }
            }
        }
        Some(c)
    }

    /// Strokes whose bounds intersect `area` (None = all). Only the header is read for the
    /// bounds test, so culling a large sheet is cheap.
    pub fn strokes_in(&self, area: Option<Rect>) -> Vec<Stroke> {
        let mut out = Vec::new();
        self.objects.for_each(|k, v| {
            if let ValueOrContainer::Value(LoroValue::Binary(b)) = v {
                if let Some(a) = area
                    && let Some(bb) = stroke_bounds(&b)
                    && !bb.intersects(&a)
                {
                    return;
                }
                if let Ok(s) = decode_stroke(k, &b) {
                    out.push(s);
                }
            }
        });
        out
    }

    /// Top and bottom of everything that lies below the line at `y` (its middle under it):
    /// strokes, images and text boxes, what [`Sheet::shift_below`] moves.
    pub fn below(&self, y: f32) -> crate::notebook::Below {
        self.beyond(crate::notebook::Axis::Down, y)
    }

    /// Moves everything below the line at `y` (its middle under it) down by `dy` (up when
    /// negative), in one step to undo: space inserted into or taken out of the page. Returns
    /// how many objects moved.
    pub fn shift_below(&self, y: f32, dy: f32) -> Result<usize> {
        self.shift_beyond(crate::notebook::Axis::Down, y, dy)
    }

    /// The near and far edge of everything past the line at `at` (its middle past it): below a
    /// line across the page ([`Axis::Down`](crate::notebook::Axis), `top`/`bottom`), or right of
    /// a line from top to bottom ([`Axis::Right`](crate::notebook::Axis), left and right edge).
    /// Strokes, images, graphs and text boxes: what [`Sheet::shift_beyond`] moves.
    pub fn beyond(&self, axis: crate::notebook::Axis, at: f32) -> crate::notebook::Below {
        let mut b = crate::notebook::Below::default();
        let mut take = |r: Rect| {
            let (a0, a1) = along(axis, &r);
            if (a0 + a1) / 2.0 >= at {
                b.top = Some(b.top.map_or(a0, |t: f32| t.min(a0)));
                b.bottom = Some(b.bottom.map_or(a1, |t: f32| t.max(a1)));
            }
        };
        self.objects.for_each(|_, v| {
            if let ValueOrContainer::Value(LoroValue::Binary(bytes)) = v
                && let Some(r) = stroke_bounds(&bytes)
            {
                take(r);
            }
        });
        for i in self.images() {
            take(i.turned().bounds());
        }
        for p in self.plots() {
            take(p.turned().bounds());
        }
        for t in self.text_boxes() {
            take(t.turned(self.box_height(&t)).bounds());
        }
        for t in self.tapes() {
            take(t.tape.bounds());
        }
        b
    }

    /// Moves everything past the line at `at` (see [`Sheet::beyond`]) by `d` along `axis` (back
    /// when negative), in one step to undo: space inserted into or taken out of the page.
    /// Returns how many objects moved.
    pub fn shift_beyond(&self, axis: crate::notebook::Axis, at: f32, d: f32) -> Result<usize> {
        if !d.is_finite() {
            return Err(Error::Invalid("bad shift".into()));
        }
        let past = |r: Rect| {
            let (a0, a1) = along(axis, &r);
            (a0 + a1) / 2.0 >= at
        };
        let down = axis == crate::notebook::Axis::Down;
        let key = if down { "y" } else { "x" };
        let mut strokes = Vec::new();
        self.objects.for_each(|k, v| {
            if let ValueOrContainer::Value(LoroValue::Binary(bytes)) = v
                && let Some(r) = stroke_bounds(&bytes)
                && past(r)
            {
                strokes.push(k.to_string());
            }
        });
        let mut n = 0;
        for id in &strokes {
            if let Some(mut s) = self.stroke(id)? {
                for p in &mut s.points {
                    if down { p.y += d } else { p.x += d }
                }
                self.objects.insert(id, LoroValue::Binary(encode_stroke(&s.brush, &s.points).into()))?;
                n += 1;
            }
        }
        for i in self.images() {
            if past(i.turned().bounds())
                && let Some(m) = self.image_map(&i.id)
            {
                m.insert(key, (if down { i.y } else { i.x } + d) as f64)?;
                n += 1;
            }
        }
        for p in self.plots() {
            if past(p.turned().bounds())
                && let Some(m) = self.plot_map(&p.id)
            {
                m.insert(key, (if down { p.y } else { p.x } + d) as f64)?;
                n += 1;
            }
        }
        for t in self.text_boxes() {
            if past(t.turned(self.box_height(&t)).bounds())
                && let Some(m) = self.text_map(&t.id)
            {
                m.insert(key, (if down { t.y } else { t.x } + d) as f64)?;
                n += 1;
            }
        }
        for t in self.tapes() {
            if past(t.tape.bounds())
                && let Some(m) = self.tape_map(&t.id)
            {
                write_tape(&m, &if down { t.tape.moved(0.0, d) } else { t.tape.moved(d, 0.0) })?;
                n += 1;
            }
        }
        self.doc.commit();
        Ok(n)
    }

    // --- what the handwriting says, headings, search ------------------------------------------

    fn index_map(&self) -> LoroMap {
        self.doc.get_map("index")
    }

    fn headings_map(&self) -> LoroMap {
        self.doc.get_map("headings")
    }

    /// The boxes of the strokes still on the page, by id.
    fn boxes_by_id(&self) -> std::collections::HashMap<String, Rect> {
        let mut out = std::collections::HashMap::new();
        self.objects.for_each(|k, v| {
            if let ValueOrContainer::Value(LoroValue::Binary(b)) = v
                && let Some(r) = stroke_bounds(&b)
            {
                out.insert(k.to_string(), r);
            }
        });
        out
    }

    /// The box around `ids` (those still there), or None if none is.
    fn box_of(boxes: &std::collections::HashMap<String, Rect>, ids: &[String]) -> Option<[f32; 4]> {
        let mut b: Option<[f32; 4]> = None;
        for id in ids {
            if let Some(r) = boxes.get(id) {
                b = Some(match b {
                    None => [r.x0, r.y0, r.x1, r.y1],
                    Some(c) => [c[0].min(r.x0), c[1].min(r.y0), c[2].max(r.x1), c[3].max(r.y1)],
                });
            }
        }
        b
    }

    /// Every stroke's id, box and kind, without reading its points (cheap: for finding the
    /// lines of handwriting on a page).
    pub fn stroke_boxes(&self) -> Vec<(String, Rect, u8)> {
        let mut out = Vec::new();
        self.objects.for_each(|k, v| {
            if let ValueOrContainer::Value(LoroValue::Binary(b)) = v
                && let Some(r) = stroke_bounds(&b)
            {
                let kind = if b[0] == STROKE_V2 { b[HEADER] } else { ink::KIND_PEN };
                out.push((k.to_string(), r, kind));
            }
        });
        out
    }

    /// The lines of handwriting as the recogniser read them, where they are now (lines whose
    /// strokes are all gone are left out).
    pub fn index_lines(&self) -> Vec<IndexLine> {
        let boxes = self.boxes_by_id();
        let mut out = Vec::new();
        self.index_map().for_each(|k, v| {
            if let ValueOrContainer::Value(LoroValue::String(s)) = v {
                let mut parts = s.split(SEP_FIELD);
                let text = parts.next().unwrap_or("").to_string();
                let alts: Vec<String> = parts.next().unwrap_or("").split(SEP_ITEM).filter(|a| !a.is_empty()).map(str::to_string).collect();
                let strokes: Vec<String> = parts.next().unwrap_or("").split(',').filter(|a| !a.is_empty()).map(str::to_string).collect();
                if let Some(b) = Self::box_of(&boxes, &strokes) {
                    out.push(IndexLine { key: k.to_string(), text, alts, strokes, x0: b[0], y0: b[1], x1: b[2], y1: b[3] });
                }
            }
        });
        out.sort_by(|a, b| a.y0.total_cmp(&b.y0).then(a.x0.total_cmp(&b.x0)));
        out
    }

    /// The keys of all stored lines (also those whose strokes are gone: to drop them).
    pub fn index_keys(&self) -> Vec<String> {
        self.index_map().keys().map(|k| k.to_string()).collect()
    }

    /// Lines read (put, by key) and lines gone (`drop`), in one step that undo leaves alone.
    pub fn set_index(&self, put: &[IndexLine], drop: &[String]) -> Result<()> {
        let m = self.index_map();
        for k in drop {
            m.delete(k)?;
        }
        for l in put {
            let clean = |t: &str| t.replace([SEP_FIELD, SEP_ITEM], " ");
            let alts: Vec<String> = l.alts.iter().map(|a| clean(a)).collect();
            let v = format!("{}{SEP_FIELD}{}{SEP_FIELD}{}", clean(&l.text), alts.join(&SEP_ITEM.to_string()), l.strokes.join(","));
            m.insert(&l.key, v)?;
        }
        self.doc.set_next_commit_origin(INDEX_ORIGIN);
        self.doc.commit();
        Ok(())
    }

    /// Marks `strokes` as a heading reading `text` (one step to undo); returns its id.
    pub fn add_heading(&self, text: &str, strokes: &[String]) -> Result<String> {
        let id = ids::new_id(self.doc.peer_id());
        self.headings_map().insert(&id, format!("{}{SEP_FIELD}{}", text.replace(SEP_FIELD, " "), strokes.join(",")))?;
        self.doc.commit();
        Ok(id)
    }

    /// A heading's words changed (its strokes stay).
    pub fn set_heading_text(&self, id: &str, text: &str) -> Result<()> {
        let Some(h) = self.headings().into_iter().find(|h| h.id == id) else { return Err(Error::NotFound(format!("heading {id}"))) };
        self.headings_map().insert(id, format!("{}{SEP_FIELD}{}", text.replace(SEP_FIELD, " "), h.strokes.join(",")))?;
        self.doc.commit();
        Ok(())
    }

    /// No longer a heading (the strokes stay).
    pub fn remove_heading(&self, id: &str) -> Result<()> {
        self.headings_map().delete(id)?;
        self.doc.commit();
        Ok(())
    }

    /// The headings the user marked, top to bottom, where their strokes are now (a heading
    /// whose strokes are all gone is left out).
    pub fn headings(&self) -> Vec<Heading> {
        let mut boxes = self.boxes_by_id();
        // A heading may also be typed: text boxes (a video's chapters put in as the outline).
        // Apps that predate it leave such headings out.
        for t in self.text_boxes() {
            let h = t.height();
            boxes.insert(t.id, Rect { x0: t.x, y0: t.y, x1: t.x + t.w, y1: t.y + h });
        }
        let mut out = Vec::new();
        self.headings_map().for_each(|k, v| {
            if let ValueOrContainer::Value(LoroValue::String(s)) = v {
                let (text, rest) = s.split_once(SEP_FIELD).unwrap_or((s.as_str(), ""));
                let strokes: Vec<String> = rest.split(',').filter(|a| !a.is_empty()).map(str::to_string).collect();
                if let Some(b) = Self::box_of(&boxes, &strokes) {
                    out.push(Heading { id: k.to_string(), text: text.to_string(), strokes, x0: b[0], y0: b[1], x1: b[2], y1: b[3] });
                }
            }
        });
        out.sort_by(|a, b| a.y0.total_cmp(&b.y0).then(a.x0.total_cmp(&b.x0)));
        out
    }

    /// Where the words of `query` are on this page (a `page_width` page): headings, handwriting
    /// (also as the recogniser's second and third guess), text boxes and a text page's body.
    /// Best first, then top to bottom. PDF text is searched by the caller (it needs the PDF).
    pub fn search(&self, query: &str, page_width: f32) -> Vec<crate::search::Hit> {
        crate::search::find(&crate::search::words(query), &self.search_texts(page_width))
    }

    /// Everything on this page a search looks at (a `page_width` page): headings, handwriting as
    /// read (with its other readings), each line of the text boxes and a text page's body, the
    /// objects of coordinate systems. What [`crate::search::find`] searches; a library-wide
    /// search keeps it so a page is read only once while it doesn't change.
    pub fn search_texts(&self, page_width: f32) -> Vec<crate::search::SearchText> {
        use crate::search::{HitKind, SearchText};
        let mut out = Vec::new();
        for h in self.headings() {
            out.push(SearchText { kind: HitKind::Heading, text: h.text, alts: Vec::new(), strokes: h.strokes, x0: h.x0, y0: h.y0, x1: h.x1, y1: h.y1 });
        }
        for l in self.index_lines() {
            out.push(SearchText { kind: HitKind::Ink, text: l.text, alts: l.alts, strokes: l.strokes, x0: l.x0, y0: l.y0, x1: l.x1, y1: l.y1 });
        }
        for t in self.text_boxes_with_body(page_width).into_iter().filter(|t| !self.is_card(&t.id)) {
            // Line by line, so a long text page points at the line that matched.
            let line_h = t.size * 1.4;
            let per_line = (t.w / (t.size * 0.5)).max(1.0);
            let mut y = t.y;
            for line in t.text.lines() {
                let rows = (line.chars().count() as f32 / per_line).ceil().max(1.0);
                if !line.trim().is_empty() {
                    out.push(SearchText { kind: HitKind::Text, text: line.trim().to_string(), alts: Vec::new(), strokes: Vec::new(), x0: t.x, y0: y, x1: t.x + t.w, y1: y + rows * line_h });
                }
                y += rows * line_h;
            }
        }
        // The objects of coordinate systems ("sin" finds f(x) = 2sin x, "Schneide" finds S).
        for p in self.plots() {
            for o in &p.objs {
                let b = p.turned().bounds();
                out.push(SearchText { kind: HitKind::Plot, text: o.def.trim().to_string(), alts: Vec::new(), strokes: Vec::new(), x0: b.x0, y0: b.y0, x1: b.x1, y1: b.y1 });
            }
        }
        // What the page showed as a web page, link cards (pkg2 Q).
        out.extend(self.web_search_texts());
        out
    }

    // --- what OCR read on a PDF page without a text layer -------------------------------------

    fn ocr_map(&self) -> LoroMap {
        self.doc.get_map("ocr")
    }

    /// The lines OCR read on this sheet's PDF page (PDF page points, as printed), or None when it
    /// was never read. Stored in the sheet, so it syncs: read once on any device, searchable on
    /// all of them (also where no OCR is, like Linux).
    pub fn pdf_ocr(&self) -> Option<Vec<(String, Rect)>> {
        let m = self.ocr_map();
        map_bool(&m, "done").filter(|d| *d)?;
        // Read before boxes were kept upright on turned pages: read again (see OCR_VERSION).
        map_f64(&m, "v").filter(|v| *v >= OCR_VERSION as f64)?;
        let lines = map_str(&m, "lines").unwrap_or_default();
        Some(
            lines
                .split(SEP_ITEM)
                .filter_map(|l| {
                    let (text, r) = l.split_once(SEP_FIELD)?;
                    let v: Vec<f32> = r.split(',').filter_map(|n| n.parse().ok()).collect();
                    (v.len() == 4 && v.iter().all(|n| n.is_finite()) && !text.trim().is_empty()).then(|| (text.to_string(), Rect::new(v[0], v[1], v[2], v[3])))
                })
                .collect(),
        )
    }

    /// What OCR read on the PDF page (none: it was read and holds no text), in one step that undo
    /// leaves alone (like the handwriting index).
    pub fn set_pdf_ocr(&self, lines: &[(String, Rect)]) -> Result<()> {
        let m = self.ocr_map();
        let clean = |t: &str| t.replace([SEP_FIELD, SEP_ITEM], " ");
        let text: Vec<String> = lines.iter().filter(|(t, _)| !t.trim().is_empty()).map(|(t, r)| format!("{}{SEP_FIELD}{},{},{},{}", clean(t), r.x0, r.y0, r.x1, r.y1)).collect();
        m.insert("lines", text.join(&SEP_ITEM.to_string()))?;
        m.insert("done", true)?;
        m.insert("v", OCR_VERSION)?;
        self.doc.set_next_commit_origin(INDEX_ORIGIN);
        self.doc.commit();
        Ok(())
    }

    /// What would stick out of a `width` × `height` page (top-left at 0, 0): strokes, images
    /// and text boxes reaching past its edges (a little slack for the stroke's own width).
    /// Used to warn before a page is turned or made smaller.
    pub fn outside(&self, width: f32, height: f32) -> Outside {
        const SLACK: f32 = 2.0;
        let out_of = |x0: f32, y0: f32, x1: f32, y1: f32| x0 < -SLACK || y0 < -SLACK || x1 > width + SLACK || y1 > height + SLACK;
        let mut o = Outside::default();
        self.objects.for_each(|_, v| {
            if let ValueOrContainer::Value(LoroValue::Binary(b)) = v
                && let Some(r) = stroke_bounds(&b)
                && out_of(r.x0, r.y0, r.x1, r.y1)
            {
                o.strokes += 1;
            }
        });
        let out_r = |r: Rect| out_of(r.x0, r.y0, r.x1, r.y1);
        o.images = self.images().iter().filter(|i| out_r(i.turned().bounds())).count() + self.plots().iter().filter(|p| out_r(p.turned().bounds())).count();
        o.texts = self.text_boxes().iter().filter(|t| out_r(t.turned(self.box_height(t)).bounds())).count();
        o
    }

    pub fn len(&self) -> usize {
        self.objects.len()
    }
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    // --- copying objects to another sheet (a board turned into pages) -------------------------

    /// Every object on the page with its box (page points): strokes and fills, pictures, graphs,
    /// text boxes, tapes. What a page made from a board takes whole.
    pub fn object_boxes(&self) -> Vec<(String, Rect)> {
        let mut out = Vec::new();
        self.objects.for_each(|k, v| {
            if let ValueOrContainer::Value(LoroValue::Binary(b)) = v
                && let Some(r) = stroke_bounds(&b)
            {
                out.push((k.to_string(), r));
            }
        });
        out.extend(self.images().into_iter().map(|i| (i.id, Rect { x0: i.x, y0: i.y, x1: i.x + i.w, y1: i.y + i.h })));
        out.extend(self.plots().into_iter().map(|p| (p.id, Rect { x0: p.x, y0: p.y, x1: p.x + p.w, y1: p.y + p.h })));
        out.extend(self.text_boxes().into_iter().map(|t| {
            let h = self.box_height(&t);
            (t.id, Rect { x0: t.x, y0: t.y, x1: t.x + t.w, y1: t.y + h })
        }));
        out.extend(self.tapes().into_iter().map(|t| (t.id, t.tape.bounds())));
        out
    }

    /// Copies objects `ids` onto sheet `to` as they are, every field of them (also ones a newer
    /// app added), with their ids, then moves them by (`dx`, `dy`); what the handwriting index
    /// and the headings say about the strokes among them goes along. One step.
    pub fn copy_objects_into(&self, ids: &[String], to: &Sheet, dx: f32, dy: f32) -> Result<()> {
        let want: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
        for id in ids {
            match self.objects.get(id) {
                Some(ValueOrContainer::Value(v)) => {
                    to.objects.insert(id, v)?;
                }
                Some(ValueOrContainer::Container(Container::Map(m))) => copy_map(&m, &to.objects.insert_container(id, LoroMap::new())?)?,
                _ => {}
            }
        }
        // Lines read and headings marked whose strokes came along (the rest of a line split
        // between two pages is read again where a recogniser is).
        // The video time of the strokes that came along.
        let (src_t, dst_t) = (self.times_map(), to.times_map());
        let mut times = Vec::new();
        src_t.for_each(|k, v| {
            if want.contains(k)
                && let ValueOrContainer::Value(v) = v
            {
                times.push((k.to_string(), v));
            }
        });
        for (k, v) in times {
            dst_t.insert(&k, v)?;
        }
        for (src, dst) in [(self.index_map(), to.index_map()), (self.headings_map(), to.headings_map())] {
            let mut keep = Vec::new();
            src.for_each(|k, v| {
                if let ValueOrContainer::Value(LoroValue::String(text)) = v {
                    let strokes = text.rsplit(SEP_FIELD).next().unwrap_or("");
                    if strokes.split(',').any(|s| want.contains(s)) {
                        keep.push((k.to_string(), text.to_string()));
                    }
                }
            });
            for (k, text) in keep {
                dst.insert(&k, text)?;
            }
        }
        to.doc.commit();
        if dx != 0.0 {
            to.shift_beyond(crate::notebook::Axis::Right, f32::NEG_INFINITY, dx)?;
        }
        if dy != 0.0 {
            to.shift_beyond(crate::notebook::Axis::Down, f32::NEG_INFINITY, dy)?;
        }
        Ok(())
    }

    /// This page as it is now, in a document of its own: what was once on it and was deleted isn't
    /// in there. For giving a page away.
    pub fn without_past(&self) -> Result<Sheet> {
        let to = Sheet::create(crate::ids::new_peer_id())?;
        copy_map(&self.objects, &to.objects)?;
        for (from, to) in [(self.times_map(), to.times_map()), (self.index_map(), to.index_map()), (self.headings_map(), to.headings_map()), (self.doc.get_map("ocr"), to.doc.get_map("ocr")), (self.doc.get_map("web"), to.doc.get_map("web"))] {
            copy_map(&from, &to)?;
        }
        let body = self.page_text();
        if !body.is_empty() {
            to.doc.get_text("body").insert(0, &body)?;
        }
        to.doc.commit();
        Ok(to)
    }

    pub fn snapshot(&self) -> Result<Vec<u8>> {
        Ok(self.doc.export(ExportMode::Snapshot)?)
    }
    pub fn version(&self) -> Vec<u8> {
        self.doc.oplog_vv().encode()
    }
    pub fn updates_since(&self, version: &[u8]) -> Result<Vec<u8>> {
        let vv = VersionVector::decode(version).map_err(|e| Error::Format(e.to_string()))?;
        Ok(self.doc.export(ExportMode::updates(&vv))?)
    }
    pub fn import(&self, bytes: &[u8]) -> Result<()> {
        self.doc.import(bytes)?;
        Ok(())
    }

    /// Whether this copy's history reaches `version` (it can be brought back to it).
    pub fn holds_version(&self, version: &[u8]) -> bool {
        crate::versions::holds(&self.doc, version)
    }

    /// Brings the sheet back to `version` (restoring a backup in place) with new operations,
    /// so every device follows. Returns whether anything changed.
    pub fn revert_to_version(&self, version: &[u8]) -> Result<bool> {
        crate::versions::revert(&self.doc, version, "restore")
    }

    /// Remembers that this copy holds everything in the file contents `bytes` (it read or wrote
    /// them).
    pub(crate) fn mark_seen(&self, bytes: &[u8]) {
        *self.seen.lock().unwrap_or_else(|p| p.into_inner()) = Some(blake3::hash(bytes));
    }

    /// Whether `bytes` are the file contents this copy last read or wrote (then they hold
    /// nothing it doesn't have).
    pub(crate) fn has_seen(&self, bytes: &[u8]) -> bool {
        *self.seen.lock().unwrap_or_else(|p| p.into_inner()) == Some(blake3::hash(bytes))
    }
}

/// A picture's or a graph's box (it turns about its middle).
fn boxed_turned(m: &LoroMap) -> Turned {
    let f = |key: &str| map_f64(m, key).unwrap_or(0.0) as f32;
    Turned::new(f("x"), f("y"), f("w"), f("h"), crate::turn::norm(f("angle")), Pivot::Center)
}

/// A picture's or a graph's box written back (place, size, angle).
fn write_turned(m: &LoroMap, t: &Turned) -> Result<()> {
    for (k, v) in [("x", t.x), ("y", t.y), ("w", t.w), ("h", t.h)] {
        m.insert(k, v as f64)?;
    }
    set_angle(m, t.angle)
}

/// An object's angle: only written when it is turned or was before (an upright object of an
/// older app stays as it was stored).
fn set_angle(m: &LoroMap, angle: f32) -> Result<()> {
    let a = crate::turn::norm(angle);
    if a != 0.0 || m.get("angle").is_some() {
        m.insert("angle", a as f64)?;
    }
    Ok(())
}

fn write_tape(m: &LoroMap, t: &Tape) -> Result<()> {
    for (k, v) in [("x0", t.x0), ("y0", t.y0), ("x1", t.x1), ("y1", t.y1), ("w", t.w)] {
        m.insert(k, v as f64)?;
    }
    m.insert("color", t.color as i64)?;
    Ok(())
}

fn map_str(m: &LoroMap, key: &str) -> Option<String> {
    match m.get(key) {
        Some(ValueOrContainer::Value(LoroValue::String(s))) => Some(s.to_string()),
        _ => None,
    }
}

fn map_bool(m: &LoroMap, key: &str) -> Option<bool> {
    match m.get(key) {
        Some(ValueOrContainer::Value(LoroValue::Bool(b))) => Some(b),
        _ => None,
    }
}

/// A plot's fields into its map: the view as keys, each object as an entry of the map "objs"
/// (its id → "definition␟order␟style"), so two devices editing different objects merge.
fn write_plot(m: &LoroMap, p: &Plot) -> Result<()> {
    for (k, v) in [("x", p.x as f64), ("y", p.y as f64), ("w", p.w as f64), ("h", p.h as f64), ("x0", p.x_min), ("x1", p.x_max), ("y0", p.y_min), ("y1", p.y_max), ("color", p.color as f64), ("width", p.width as f64)] {
        m.insert(k, v)?;
    }
    for (k, v) in [("axes", p.axes), ("grid", p.grid), ("minor", p.minor), ("clean", p.clean), ("pi", p.pi), ("align", p.align), ("interactive", p.interactive)] {
        m.insert(k, v)?;
    }
    let clean = |s: &str| s.replace([SEP_FIELD, SEP_ITEM], " ");
    m.insert("xname", clean(&p.x_name))?;
    m.insert("yname", clean(&p.y_name))?;
    m.insert("snap", p.snap.code())?;
    let objs = m.ensure_mergeable_map("objs")?;
    let mut keep = std::collections::HashSet::new();
    for o in &p.objs {
        let v = format!("{}{SEP_FIELD}{}{SEP_FIELD}{}", clean(&o.def), o.order, encode_style(&o.style));
        keep.insert(o.id.clone());
        if map_str(&objs, &o.id).as_deref() != Some(v.as_str()) {
            objs.insert(&o.id, v)?;
        }
    }
    let mut gone = Vec::new();
    objs.for_each(|k, _| {
        if !keep.contains(k) {
            gone.push(k.to_string());
        }
    });
    for k in gone {
        objs.delete(&k)?;
    }
    Ok(())
}

const SEP_STYLE: char = '\u{1d}';

fn encode_style(s: &Style) -> String {
    let mut kv: Vec<String> = vec![format!("c={:08x}", s.color)];
    if s.width > 0.0 {
        kv.push(format!("w={}", s.width));
    }
    if s.line != LineStyle::Solid {
        kv.push(format!("l={}", s.line.code()));
    }
    match s.point {
        PointStyle::Dot => {}
        PointStyle::Cross => kv.push("p=cross".into()),
        PointStyle::Ring => kv.push("p=ring".into()),
    }
    if s.size > 0.0 {
        kv.push(format!("s={}", s.size));
    }
    if s.fill > 0.0 {
        kv.push(format!("f={}", s.fill));
    }
    kv.push(format!(
        "lb={}",
        match s.label {
            LabelMode::Off => "off",
            LabelMode::Name => "name",
            LabelMode::NameValue => "nv",
            LabelMode::Value => "val",
            LabelMode::Caption => "cap",
        }
    ));
    if !s.caption.is_empty() {
        kv.push(format!("cap={}", s.caption.replace([SEP_STYLE, SEP_FIELD, SEP_ITEM], " ")));
    }
    if !s.visible {
        kv.push("v=0".into());
    }
    if s.aux {
        kv.push("aux=1".into());
    }
    if s.fixed {
        kv.push("fix=1".into());
    }
    if let Some(sl) = s.slider {
        kv.push(format!("sl={},{},{}", sl.min, sl.max, sl.step));
    }
    if s.special != 0 {
        kv.push(format!("sp={}", s.special));
    }
    if s.coords {
        kv.push("co=1".into());
    }
    if let Some((x, y)) = s.at {
        kv.push(format!("at={x},{y}"));
    }
    kv.join(&SEP_STYLE.to_string())
}

fn decode_style(src: &str) -> Style {
    let mut s = Style::default();
    for kv in src.split(SEP_STYLE) {
        let Some((k, v)) = kv.split_once('=') else { continue };
        let nums = |v: &str| v.split(',').filter_map(|x| x.parse::<f64>().ok()).collect::<Vec<_>>();
        match k {
            "c" => s.color = u32::from_str_radix(v, 16).unwrap_or(s.color),
            "w" => s.width = v.parse().unwrap_or(0.0),
            "l" => s.line = LineStyle::from_code(v),
            "p" => {
                s.point = match v {
                    "cross" => PointStyle::Cross,
                    "ring" => PointStyle::Ring,
                    _ => PointStyle::Dot,
                }
            }
            "s" => s.size = v.parse().unwrap_or(0.0),
            "f" => s.fill = v.parse().unwrap_or(0.0),
            "lb" => {
                s.label = match v {
                    "name" => LabelMode::Name,
                    "nv" => LabelMode::NameValue,
                    "val" => LabelMode::Value,
                    "cap" => LabelMode::Caption,
                    _ => LabelMode::Off,
                }
            }
            "cap" => s.caption = v.to_string(),
            "v" => s.visible = v != "0",
            "aux" => s.aux = v == "1",
            "fix" => s.fixed = v == "1",
            "sl" => {
                let n = nums(v);
                if n.len() == 3 {
                    s.slider = Some(Slider { min: n[0], max: n[1], step: n[2] });
                }
            }
            "sp" => s.special = v.parse().unwrap_or(0),
            "co" => s.coords = v == "1",
            "at" => {
                let n = nums(v);
                if n.len() == 2 {
                    s.at = Some((n[0] as f32, n[1] as f32));
                }
            }
            _ => {}
        }
    }
    s
}

fn read_plot(id: &str, m: &LoroMap) -> Plot {
    let f = |k: &str, d: f64| map_f64(m, k).unwrap_or(d);
    let mut p = Plot {
        id: id.to_string(),
        x: f("x", 0.0) as f32,
        y: f("y", 0.0) as f32,
        w: f("w", 1.0) as f32,
        h: f("h", 1.0) as f32,
        x_min: f("x0", -5.0),
        x_max: f("x1", 5.0),
        y_min: f("y0", -5.0),
        y_max: f("y1", 5.0),
        axes: map_bool(m, "axes").unwrap_or(true),
        grid: map_bool(m, "grid").unwrap_or(false),
        minor: map_bool(m, "minor").unwrap_or(false),
        clean: map_bool(m, "clean").unwrap_or(false),
        color: f("color", 0xFF20_2428u32 as f64) as u32,
        width: f("width", 1.2) as f32,
        pi: map_bool(m, "pi").unwrap_or(false),
        x_name: map_str(m, "xname").unwrap_or_default(),
        y_name: map_str(m, "yname").unwrap_or_default(),
        snap: Snap::from_code(&map_str(m, "snap").unwrap_or_default()),
        align: map_bool(m, "align").unwrap_or(true),
        interactive: map_bool(m, "interactive").unwrap_or(false),
        objs: Vec::new(),
        angle: crate::turn::norm(f("angle", 0.0) as f32),
    };
    if let Some(ValueOrContainer::Container(Container::Map(objs))) = m.get("objs") {
        objs.for_each(|k, v| {
            if let ValueOrContainer::Value(LoroValue::String(s)) = v {
                let mut parts = s.split(SEP_FIELD);
                let def = parts.next().unwrap_or("").to_string();
                let order = parts.next().and_then(|o| o.parse().ok()).unwrap_or(0.0);
                let style = decode_style(parts.next().unwrap_or(""));
                p.objs.push(Obj { id: k.to_string(), def, style, order });
            }
        });
        p.objs.sort_by(|a, b| a.order.total_cmp(&b.order).then(a.id.cmp(&b.id)));
    } else {
        p.objs = legacy_objs(id, m);
    }
    p
}

/// A plot of n0te 0.22–0.23 (functions in one string, marks, points) as objects.
fn legacy_objs(id: &str, m: &LoroMap) -> Vec<Obj> {
    let names = ["f", "g", "h", "k", "p", "q", "r", "s"];
    let marks = map_f64(m, "marks").unwrap_or(0.0) as u8;
    let coords = map_bool(m, "coords").unwrap_or(false);
    let named = map_bool(m, "names").unwrap_or(false);
    let mut out = Vec::new();
    let mut order = 0.0;
    let mut next = |out: &mut Vec<Obj>, def: String, style: Style| {
        order += 1.0;
        out.push(Obj { id: format!("{id}-{}", out.len()), def, style, order });
    };
    let mut areas = Vec::new();
    for (i, item) in map_str(m, "fns").unwrap_or_default().split(SEP_ITEM).filter(|s| !s.is_empty()).enumerate() {
        let mut parts = item.split(SEP_FIELD);
        let expr = parts.next().unwrap_or("").trim().to_string();
        let color = parts.next().and_then(|c| u32::from_str_radix(c, 16).ok()).unwrap_or(0xFF20_2428);
        let line = LineStyle::from_code(parts.next().unwrap_or(""));
        let area = parts.next().filter(|a| !a.is_empty()).map(|a| a.split(';').map(|x| x.to_string()).collect::<Vec<_>>());
        let n = names.get(i).copied().unwrap_or("f");
        if expr.is_empty() {
            continue;
        }
        let def = match expr.split_once('=') {
            Some((lhs, rhs)) if lhs.trim().eq_ignore_ascii_case("x") => format!("{n}: x = {}", rhs.trim()),
            Some((_, rhs)) => format!("{n}(x) = {}", rhs.trim()),
            None => format!("{n}(x) = {expr}"),
        };
        let style = Style { color, line, special: marks, coords, label: if named { LabelMode::Name } else { LabelMode::Off }, ..Style::default() };
        next(&mut out, def, style);
        if let Some(a) = area
            && a.len() >= 2
        {
            areas.push((n.to_string(), a, color));
        }
    }
    for (k, (n, a, color)) in areas.into_iter().enumerate() {
        let to = a.get(2).and_then(|j| j.parse::<usize>().ok()).and_then(|j| names.get(j));
        let def = match to {
            Some(g) => format!("fläche{} = IntegralZwischen({n}, {g}, {}, {})", k + 1, a[0], a[1]),
            None => format!("fläche{} = Integral({n}, {}, {})", k + 1, a[0], a[1]),
        };
        let label = if coords { LabelMode::Value } else { LabelMode::Off };
        next(&mut out, def, Style { color, fill: 0.5, label, ..Style::default() });
    }
    for item in map_str(m, "pts").unwrap_or_default().split(SEP_ITEM).filter(|s| !s.is_empty()) {
        let v: Vec<&str> = item.split(SEP_FIELD).collect();
        if v.len() == 3 {
            let style = Style { color: 0xFF15_65C0, label: if coords { LabelMode::NameValue } else { LabelMode::Name }, ..Style::default() };
            next(&mut out, format!("{} = ({}, {})", v[0], v[1], v[2]), style);
        }
    }
    out
}

fn map_f64(m: &LoroMap, key: &str) -> Option<f64> {
    match m.get(key) {
        Some(ValueOrContainer::Value(LoroValue::Double(d))) => Some(d),
        Some(ValueOrContainer::Value(LoroValue::I64(i))) => Some(i as f64),
        _ => None,
    }
}

/// The area eraser on one stroke: the pieces that stay when the parts under the eraser path
/// (x, y, radius per dab) are cut away, or None if the path doesn't touch the stroke. Specks
/// are dropped. Shared by [`Sheet::erase_area`] and live previews of someone erasing.
pub fn cut_stroke(points: &[InkPoint], width: f32, path: &[(f32, f32, f32)]) -> Option<Vec<Vec<InkPoint>>> {
    let extra = width * 0.35;
    let pts = resample(points, 0.75);
    let keep: Vec<bool> = pts.iter().map(|p| !under_tip(p.x, p.y, path, extra)).collect();
    if keep.iter().all(|&k| k) {
        return None;
    }
    let mut runs = Vec::new();
    let mut run: Vec<InkPoint> = Vec::new();
    let mut flush = |run: &mut Vec<InkPoint>| {
        // Keep pieces that are more than a speck.
        if run.len() >= 2 || (run.len() == 1 && points.len() == 1) {
            runs.push(std::mem::take(run));
        }
        run.clear();
    };
    for (p, k) in pts.iter().zip(&keep) {
        if *k {
            run.push(*p);
        } else {
            flush(&mut run);
        }
    }
    flush(&mut run);
    Some(runs)
}

/// The bounds of a run of points drawn `width` wide (for strokes made on the fly).
pub fn bounds_of(points: &[InkPoint], width: f32) -> Rect {
    let xy: Vec<(f32, f32)> = points.iter().map(|p| (p.x, p.y)).collect();
    path_bounds(&xy, width / 2.0 + 1.0).unwrap_or(Rect::EMPTY)
}

fn path_bounds(path: &[(f32, f32)], radius: f32) -> Option<Rect> {
    if path.is_empty() {
        return None;
    }
    let mut bb = Rect::EMPTY;
    for &(x, y) in path {
        bb = bb.include(x, y);
    }
    Some(bb.inflate(radius + 20.0))
}

/// Whether (x, y) lies under an eraser path whose tip radius varies along it (+ `extra`).
fn under_tip(x: f32, y: f32, path: &[(f32, f32, f32)], extra: f32) -> bool {
    match path.len() {
        0 => false,
        1 => (x - path[0].0).hypot(y - path[0].1) <= path[0].2 + extra,
        _ => path.windows(2).any(|w| seg_dist(x, y, w[0].0, w[0].1, w[1].0, w[1].1) <= w[0].2.max(w[1].2) + extra),
    }
}

fn dist_to_path(x: f32, y: f32, path: &[(f32, f32)]) -> f32 {
    match path.len() {
        0 => f32::INFINITY,
        1 => (x - path[0].0).hypot(y - path[0].1),
        _ => path.windows(2).map(|w| seg_dist(x, y, w[0].0, w[0].1, w[1].0, w[1].1)).fold(f32::INFINITY, f32::min),
    }
}

/// Samples at most `step` apart (pressure and time interpolated), so a cut lands where the
/// eraser is and not at the next input sample.
fn resample(points: &[InkPoint], step: f32) -> Vec<InkPoint> {
    let mut out = Vec::with_capacity(points.len() * 2);
    for (i, p) in points.iter().enumerate() {
        if i > 0 {
            let a = points[i - 1];
            let d = (p.x - a.x).hypot(p.y - a.y);
            let n = (d / step).floor() as usize;
            for k in 1..n.min(400) {
                let t = k as f32 / n as f32;
                out.push(InkPoint {
                    x: a.x + (p.x - a.x) * t,
                    y: a.y + (p.y - a.y) * t,
                    pressure: a.pressure + (p.pressure - a.pressure) * t,
                    t_ms: a.t_ms + ((p.t_ms as f32 - a.t_ms as f32) * t) as u32,
                });
            }
        }
        out.push(*p);
    }
    out
}

/// How much of a stroke's length must lie inside a lasso to select it: a straight line a
/// quarter (circling part of a long line takes it), anything else half. `chord` is the distance
/// from its start to its end, `length` the way along it. (The Android app uses it too.)
pub fn lasso_share(chord: f32, length: f32) -> f32 {
    if length > 0.0 && chord >= 0.9 * length { 0.25 } else { 0.5 }
}

/// Whether a lasso (closed polygon, x,y pairs) takes the stroke along `points`: its share
/// ([`lasso_share`]) inside, measured along its length in pieces of at most 3 pt (a line drawn as
/// a shape is two points far apart).
pub fn lasso_takes(points: &[InkPoint], polygon: &[f32]) -> bool {
    let Some(first) = points.first() else { return false };
    let (mut inside, mut all) = (0.0f32, 0.0f32);
    for w in points.windows(2) {
        let (dx, dy) = (w[1].x - w[0].x, w[1].y - w[0].y);
        let len = dx.hypot(dy);
        if len <= 0.0 || !len.is_finite() {
            continue;
        }
        let n = (len / 3.0).ceil().clamp(1.0, 4096.0) as usize;
        for k in 0..n {
            let t = (k as f32 + 0.5) / n as f32;
            if point_in_polygon(w[0].x + dx * t, w[0].y + dy * t, polygon) {
                inside += len / n as f32;
            }
        }
        all += len;
    }
    if all < 0.5 {
        return point_in_polygon(first.x, first.y, polygon);
    }
    let last = points[points.len() - 1];
    inside >= all * lasso_share((last.x - first.x).hypot(last.y - first.y), all)
}

/// Whether (x, y) is inside filled area `s` (a [`ink::KIND_FILL`] stroke; holes are joined in
/// by zero-width links, so the even-odd test leaves them out).
fn inside_fill(s: &Stroke, x: f32, y: f32) -> bool {
    if s.brush.base_kind() != ink::KIND_FILL || s.points.len() < 3 {
        return false;
    }
    let flat: Vec<f32> = s.points.iter().flat_map(|p| [p.x, p.y]).collect();
    point_in_polygon(x, y, &flat)
}

fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let len2 = dx * dx + dy * dy;
    let t = if len2 < 1e-9 { 0.0 } else { (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0) };
    (px - (ax + t * dx)).hypot(py - (ay + t * dy))
}

/// Even-odd point-in-polygon test (x,y pairs).
fn point_in_polygon(x: f32, y: f32, poly: &[f32]) -> bool {
    let n = poly.len() / 2;
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi, xj, yj) = (poly[2 * i], poly[2 * i + 1], poly[2 * j], poly[2 * j + 1]);
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

// Stroke record v1: [1][width f32][thinning f32][color u32][x0 y0 x1 y1 f32][points…]
// Stroke record v2: [2][same as v1 up to the bounds][kind u8][points…] (only when kind != pen,
// so plain strokes stay readable by older apps).
const HEADER: usize = 1 + 4 + 4 + 4 + 16;
const STROKE_V2: u8 = 2;

/// A sample that can be stored: a position that is a number (a confused digitizer or a broken
/// transform can send NaN or ±∞).
fn sample_ok(p: &InkPoint) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

/// What a stroke is stored as: only samples that are numbers, within reach (the ink encoding's
/// range), pressure 0..1, and a brush whose width and thinning are numbers. So its bounds are
/// numbers too, and a bad sample can't put a stroke in every viewport or at 10^38.
fn clean_stroke(brush: &Brush, points: &[InkPoint]) -> (Brush, Option<Vec<InkPoint>>) {
    let m = ink::MAX_COORD;
    let fine = |p: &InkPoint| sample_ok(p) && p.x.abs() <= m && p.y.abs() <= m && (0.0..=1.0).contains(&p.pressure);
    let pts = (!points.iter().all(fine)).then(|| {
        points
            .iter()
            .filter(|p| sample_ok(p))
            .map(|p| InkPoint { x: p.x.clamp(-m, m), y: p.y.clamp(-m, m), pressure: if p.pressure.is_finite() { p.pressure.clamp(0.0, 1.0) } else { 0.5 }, t_ms: p.t_ms })
            .collect()
    });
    let width = if brush.width.is_finite() && brush.width >= 0.0 { brush.width.min(m) } else { Brush::default().width };
    let thinning = if brush.thinning.is_finite() { brush.thinning.clamp(0.0, 1.0) } else { 0.0 };
    (Brush { width, thinning, ..*brush }, pts)
}

fn encode_stroke(brush: &Brush, points: &[InkPoint]) -> Vec<u8> {
    let (brush, cleaned) = clean_stroke(brush, points);
    let (brush, points) = (&brush, cleaned.as_deref().unwrap_or(points));
    let bb = ink::bounds(points, brush);
    let pts = ink::encode_points(points);
    let mut out = Vec::with_capacity(HEADER + 1 + pts.len());
    out.push(if brush.kind == ink::KIND_PEN { STROKE_V1 } else { STROKE_V2 });
    out.extend_from_slice(&brush.width.to_le_bytes());
    out.extend_from_slice(&brush.thinning.to_le_bytes());
    out.extend_from_slice(&brush.color.to_le_bytes());
    for v in [bb.x0, bb.y0, bb.x1, bb.y1] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    if brush.kind != ink::KIND_PEN {
        out.push(brush.kind);
    }
    out.extend_from_slice(&pts);
    out
}

fn f32_at(b: &[u8], i: usize) -> f32 {
    f32::from_le_bytes(b[i..i + 4].try_into().expect("4 bytes"))
}

fn known(b: &[u8]) -> bool {
    (b.len() >= HEADER && b[0] == STROKE_V1) || (b.len() > HEADER && b[0] == STROKE_V2)
}

/// Commits from the handwriting recogniser carry this origin (undo skips them).
const INDEX_ORIGIN: &str = "index";
/// Pages turned ([`Sheet::turn_page`]) carry this origin: undo skips them too.
const TURN_ORIGIN: &str = "turn";
/// A web page's picture of itself ([`Sheet::set_web_snapshot`]): undo skips it too.
const WEB_ORIGIN: &str = "web";
/// The video time of strokes ([`Sheet::set_stroke_times`]) and a video's picture renewed
/// ([`Sheet::set_video_picture`]): undo skips them too.
const VIDEO_ORIGIN: &str = "video";
/// The object id of a live web page's picture ([`Sheet::web_snapshot`]).
pub const WEB_SNAPSHOT_ID: &str = "__web";
/// Separators inside a stored index line / heading (control characters, never typed).
const SEP_FIELD: char = '\u{1f}';
/// What OCR read is kept with this version ("v" in the map "ocr"). 2: boxes on the PDF page as
/// printed also for turned pages; what development builds stored before (no "v", boxes of a
/// turned page in the wrong size) is read again once.
const OCR_VERSION: i64 = 2;
const SEP_ITEM: char = '\u{1e}';

/// A line of handwriting as the recogniser read it: its best reading, the next guesses, the
/// strokes it is made of, and where they are now. `key` names the line (the app derives it
/// from the strokes, so a line read again replaces itself).
#[derive(Debug, Clone, PartialEq)]
pub struct IndexLine {
    pub key: String,
    pub text: String,
    pub alts: Vec<String>,
    pub strokes: Vec<String>,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// A heading the user marked: its words, the strokes it is made of, where they are now.
#[derive(Debug, Clone, PartialEq)]
pub struct Heading {
    pub id: String,
    pub text: String,
    pub strokes: Vec<String>,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// A text box's height follows its text: estimated from its lines and their length.
/// A box's start and end along `axis` (top and bottom, or left and right).
fn along(axis: crate::notebook::Axis, r: &Rect) -> (f32, f32) {
    match axis {
        crate::notebook::Axis::Down => (r.y0, r.y1),
        crate::notebook::Axis::Right => (r.x0, r.x1),
    }
}

fn text_box_height(t: &TextBox) -> f32 {
    let per_line = (t.w / (t.size * 0.5)).max(1.0);
    let lines: f32 = t.text.lines().map(|l| (l.chars().count() as f32 / per_line).ceil().max(1.0)).sum::<f32>().max(1.0);
    lines * t.size * 1.4
}

/// `src`'s entries into `dst`, containers copied deep (a mergeable child stays mergeable, as
/// the writers expect it).
fn copy_map(src: &LoroMap, dst: &LoroMap) -> Result<()> {
    let mut items = Vec::new();
    src.for_each(|k, v| items.push((k.to_string(), v)));
    for (k, v) in items {
        match v {
            ValueOrContainer::Value(x) => {
                dst.insert(&k, x)?;
            }
            ValueOrContainer::Container(Container::Map(m)) => {
                let child = if m.id().is_mergeable() { dst.ensure_mergeable_map(&k)? } else { dst.insert_container(&k, LoroMap::new())? };
                copy_map(&m, &child)?;
            }
            ValueOrContainer::Container(Container::Text(t)) => {
                dst.insert_container(&k, LoroText::new())?.insert(0, &t.to_string())?;
            }
            ValueOrContainer::Container(Container::List(l)) => copy_list(&l, &dst.insert_container(&k, loro::LoroList::new())?)?,
            // No object of a page holds anything else.
            ValueOrContainer::Container(_) => {}
        }
    }
    Ok(())
}

fn copy_list(src: &loro::LoroList, dst: &loro::LoroList) -> Result<()> {
    let mut items = Vec::new();
    src.for_each(|v| items.push(v));
    for v in items {
        match v {
            ValueOrContainer::Value(x) => dst.push(x)?,
            ValueOrContainer::Container(Container::Map(m)) => copy_map(&m, &dst.push_container(LoroMap::new())?)?,
            ValueOrContainer::Container(Container::Text(t)) => {
                dst.push_container(LoroText::new())?.insert(0, &t.to_string())?;
            }
            ValueOrContainer::Container(Container::List(l)) => copy_list(&l, &dst.push_container(loro::LoroList::new())?)?,
            ValueOrContainer::Container(_) => {}
        }
    }
    Ok(())
}

fn stroke_bounds(b: &[u8]) -> Option<Rect> {
    known(b).then(|| Rect { x0: f32_at(b, 13), y0: f32_at(b, 17), x1: f32_at(b, 21), y1: f32_at(b, 25) })
}

fn decode_stroke(id: &str, b: &[u8]) -> Result<Stroke> {
    if !known(b) {
        return Err(Error::Format("unknown stroke record".into()));
    }
    let (kind, at) = if b[0] == STROKE_V2 { (b[HEADER], HEADER + 1) } else { (ink::KIND_PEN, HEADER) };
    let brush = Brush { width: f32_at(b, 1), thinning: f32_at(b, 5), color: u32::from_le_bytes(b[9..13].try_into().expect("4 bytes")), kind };
    Ok(Stroke { id: id.to_string(), brush, bounds: stroke_bounds(b).expect("checked"), points: ink::decode_points(&b[at..])? })
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_sticks_out_of_a_turned_page_is_counted() {
        use crate::ink::{Brush, InkPoint};
        let s = super::Sheet::create(1).unwrap();
        let p = |x: f32, y: f32| InkPoint { x, y, pressure: 0.5, t_ms: 0 };
        let brush = Brush { width: 2.0, thinning: 0.0, color: 0xFF000000, kind: 0 };
        // Near the top: fits portrait and landscape A4. Low on the page: only portrait.
        s.add_stroke(brush, &[p(100.0, 100.0), p(200.0, 120.0)]).unwrap();
        s.add_stroke(brush, &[p(100.0, 700.0), p(300.0, 760.0)]).unwrap();
        s.add_image("b", 400.0, 650.0, 100.0, 80.0).unwrap();
        s.add_text_box(56.0, 620.0, 200.0, 12.0, "Unten").unwrap();
        assert!(s.outside(595.0, 842.0).is_empty(), "everything is on the portrait page");
        let o = s.outside(842.0, 595.0);
        assert_eq!((o.strokes, o.images, o.texts), (1, 1, 1));
        assert_eq!(o.describe(), "1 Strich, 1 Bild und 1 Textfeld");
        let mut sum = o;
        sum.add(o);
        assert_eq!(sum.describe(), "2 Striche, 2 Bilder und 2 Textfelder");
    }

    use super::*;

    #[test]
    fn a_web_pages_picture_lies_under_everything_and_is_no_picture_of_the_users() {
        let s = Sheet::create(1).unwrap();
        assert!(s.web_snapshot().is_none());
        let img = s.add_image("pic", 10.0, 10.0, 50.0, 50.0).unwrap();
        assert!(s.set_web_snapshot("snap1", 960.0, 540.0).unwrap());
        assert!(!s.set_web_snapshot("snap1", 960.0, 540.0).unwrap(), "the same picture again changes nothing");
        assert_eq!(s.web_snapshot().map(|i| (i.blob, i.w, i.h)), Some(("snap1".to_string(), 960.0, 540.0)));
        // Not among the pictures: nothing selects, moves or erases it; exports draw it first.
        assert_eq!(s.images().iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec![img.as_str()]);
        assert_eq!(s.images_with_web().iter().map(|i| i.blob.as_str()).collect::<Vec<_>>(), vec!["snap1", "pic"]);
        assert!(s.lasso_objects(&[-100.0, -100.0, 2000.0, -100.0, 2000.0, 2000.0, -100.0, 2000.0]).iter().all(|id| id != WEB_SNAPSHOT_ID));
        assert!(s.object_boxes().iter().all(|(id, _)| id != WEB_SNAPSHOT_ID));
        s.transform(&[WEB_SNAPSHOT_ID.to_string()], 50.0, 50.0, 2.0, 0.0, 0.0).unwrap();
        s.place_image(WEB_SNAPSHOT_ID, 5.0, 5.0, 5.0, 5.0).unwrap_err();
        assert_eq!(s.web_snapshot().map(|i| (i.x, i.y, i.w)), Some((0.0, 0.0, 960.0)));
        // A new picture isn't undone (undo takes back the user's picture instead).
        s.set_web_snapshot("snap2", 960.0, 540.0).unwrap();
        assert!(s.undo().unwrap());
        assert_eq!(s.web_snapshot().map(|i| i.blob), Some("snap2".to_string()));
        assert!(s.images().is_empty());
        // An app that predates web pages sees an ordinary picture over the whole page, under the rest.
        let m = match s.objects.get(WEB_SNAPSHOT_ID) {
            Some(ValueOrContainer::Container(Container::Map(m))) => m,
            _ => panic!("stored as a map"),
        };
        assert_eq!((map_str(&m, "kind").as_deref(), map_f64(&m, "z"), map_f64(&m, "w")), (Some("image"), Some(0.0), Some(960.0)));
        // On another device too.
        let b = Sheet::load(2, &s.snapshot().unwrap()).unwrap();
        assert_eq!(b.web_snapshot().map(|i| i.blob), Some("snap2".to_string()));
        // "Als Bild festhalten": an ordinary picture now, under the others.
        let id = s.freeze_web_snapshot().unwrap().unwrap();
        assert!(s.web_snapshot().is_none());
        assert_eq!(s.images().first().map(|i| (i.id.clone(), i.blob.clone(), i.w)), Some((id, "snap2".to_string(), 960.0)));
        assert_eq!(s.freeze_web_snapshot().unwrap(), None);
        assert!(s.set_web_snapshot("", 1.0, 1.0).is_err());
    }

    #[test]
    fn a_lasso_takes_a_straight_line_from_a_quarter_and_writing_from_half() {
        let p = |x: f32, y: f32| InkPoint { x, y, pressure: 0.5, t_ms: 0 };
        // The lasso: a box around x 0..130.
        let lasso = [-10.0, -50.0, 130.0, -50.0, 130.0, 50.0, -10.0, 50.0];
        // A line of 400 pt drawn as a shape (two points): 30 % inside is enough.
        assert!(lasso_takes(&[p(0.0, 0.0), p(400.0, 0.0)], &lasso));
        assert!(!lasso_takes(&[p(0.0, 0.0), p(800.0, 0.0)], &lasso), "15 % is not");
        // Writing (a zigzag, not straight) with 30 % inside: no; with 60 %: yes.
        let zig = |w: f32| (0..=40).map(|i| p(i as f32 * w / 40.0, if i % 2 == 0 { -10.0 } else { 10.0 })).collect::<Vec<_>>();
        assert!(!lasso_takes(&zig(400.0), &lasso));
        assert!(lasso_takes(&zig(200.0), &lasso));
    }

    #[test]
    fn the_stroke_eraser_takes_a_fill_whole_and_the_area_eraser_cuts_holes() {
        let s = Sheet::create(1).unwrap();
        let p = |x: f32, y: f32| InkPoint { x, y, pressure: 0.5, t_ms: 0 };
        let fill = Brush { width: 0.0, thinning: 0.0, color: 0x553366FF, kind: crate::ink::KIND_FILL };
        let square = [p(100.0, 100.0), p(300.0, 100.0), p(300.0, 300.0), p(100.0, 300.0), p(100.0, 100.0)];
        let id = s.add_stroke(fill, &square).unwrap();
        // The stroke eraser in the middle of it, far from its outline.
        assert_eq!(s.hit_test(200.0, 200.0, 4.0), vec![id.clone()]);
        assert!(s.hit_test(400.0, 200.0, 4.0).is_empty(), "beside it");
        // The area eraser over its inside: a hole there, the rest stays (one fill, same colour).
        assert_eq!(s.erase_area(&[(190.0, 200.0, 5.0), (210.0, 200.0, 5.0)]).unwrap(), 1);
        let left = s.strokes_in(None);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].brush, fill);
        let inside = |x: f32, y: f32| inside_fill(&left[0], x, y);
        assert!(!inside(200.0, 200.0) && !inside(192.0, 203.0), "the hole");
        assert!(inside(200.0, 220.0) && inside(120.0, 120.0), "the rest");
        // Across it, top to bottom: two pieces.
        assert_eq!(s.erase_area(&[(150.0, 80.0, 6.0), (150.0, 320.0, 6.0)]).unwrap(), 1);
        let pieces = s.strokes_in(None);
        assert_eq!(pieces.len(), 2);
        assert!(pieces.iter().any(|f| inside_fill(f, 120.0, 200.0)) && pieces.iter().any(|f| inside_fill(f, 250.0, 250.0)));
        // Past it: nothing changes; one undo step brings each cut back.
        assert_eq!(s.erase_area(&[(400.0, 400.0, 5.0)]).unwrap(), 0);
        assert!(s.undo().unwrap());
        assert_eq!(s.strokes_in(None).len(), 1);
    }

    #[test]
    fn changes_since_a_mark_name_just_what_changed() {
        let s = Sheet::create(1).unwrap();
        let p = |x: f32, y: f32| InkPoint { x, y, pressure: 0.5, t_ms: 0 };
        let brush = Brush { width: 2.0, thinning: 0.0, color: 0xFF000000, kind: 0 };
        let a = s.add_stroke(brush, &[p(100.0, 100.0), p(140.0, 110.0)]).unwrap();
        let b = s.add_stroke(brush, &[p(150.0, 100.0), p(190.0, 110.0)]).unwrap();
        let m0 = s.version_mark();
        let none = s.changes_since(&m0).unwrap();
        assert!(none.strokes.is_empty() && none.gone.is_empty() && !none.other);
        s.transform(std::slice::from_ref(&a), 5.0, 0.0, 1.0, 0.0, 0.0).unwrap();
        let c = s.add_stroke(brush, &[p(10.0, 10.0), p(20.0, 20.0)]).unwrap();
        s.remove(std::slice::from_ref(&b)).unwrap();
        let ch = s.changes_since(&m0).unwrap();
        let mut ids: Vec<&str> = ch.strokes.iter().map(|s| s.id.as_str()).collect();
        ids.sort();
        let mut want = vec![a.as_str(), c.as_str()];
        want.sort();
        assert_eq!(ids, want, "moved and added");
        assert!((ch.strokes.iter().find(|s| s.id == a).unwrap().points[0].x - 105.0).abs() < 0.01, "as it is now");
        assert_eq!(ch.gone, vec![b.clone()]);
        assert!(!ch.other);
        // A text box is something else; a copy of the sheet tells the same.
        let m1 = s.version_mark();
        s.add_text_box(10.0, 10.0, 100.0, 12.0, "Hallo").unwrap();
        let copy = Sheet::load(2, &s.snapshot().unwrap()).unwrap();
        let ch = copy.changes_since(&m1).unwrap();
        assert!(ch.other && ch.strokes.is_empty());
        // A picture deleted is named as gone (a view keeping what it read checks its pictures
        // against it: a deleted picture stayed on the screen, item 15).
        let pic = s.add_image("ab12", 10.0, 20.0, 100.0, 50.0).unwrap();
        let m2 = s.version_mark();
        s.remove(std::slice::from_ref(&pic)).unwrap();
        assert_eq!(s.changes_since(&m2).unwrap().gone, vec![pic]);
        // A history the copy doesn't have: can't tell.
        let other = Sheet::create(3).unwrap();
        other.add_stroke(brush, &[p(1.0, 1.0), p(2.0, 2.0)]).unwrap();
        assert!(Sheet::create(4).unwrap().changes_since(&other.version_mark()).is_none());
    }

    #[test]
    fn what_the_handwriting_says_is_searchable_and_not_undone() {
        let s = Sheet::create(1).unwrap();
        let p = |x: f32, y: f32| InkPoint { x, y, pressure: 0.5, t_ms: 0 };
        let brush = Brush { width: 2.0, thinning: 0.0, color: 0xFF000000, kind: 0 };
        let a = s.add_stroke(brush, &[p(100.0, 100.0), p(140.0, 110.0)]).unwrap();
        let b = s.add_stroke(brush, &[p(150.0, 100.0), p(190.0, 110.0)]).unwrap();
        let c = s.add_stroke(brush, &[p(100.0, 300.0), p(200.0, 310.0)]).unwrap();
        let line = |key: &str, text: &str, alts: &[&str], strokes: &[&String]| IndexLine {
            key: key.into(), text: text.into(), alts: alts.iter().map(|a| a.to_string()).collect(),
            strokes: strokes.iter().map(|s| s.to_string()).collect(), x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0,
        };
        s.set_index(&[line("l1", "Grenzwert der Folge", &["Grenzwert der Falge"], &[&a, &b]), line("l2", "Beweis", &[], &[&c])], &[]).unwrap();
        let lines = s.index_lines();
        assert_eq!(lines.len(), 2);
        assert!((lines[0].x0 - 99.0).abs() < 2.0 && lines[0].x1 > 189.0, "box from the strokes: {:?}", lines[0]);
        // Undo takes back the last stroke, not what the recogniser wrote.
        assert!(s.undo().unwrap());
        assert_eq!(s.index_lines().len(), 1, "the line of the undone stroke is gone with it, the other stays");
        s.redo().unwrap();
        // Headings: marked by the user, undoable, found first.
        let h = s.add_heading("Satz 3: Grenzwerte", &[c.clone()]).unwrap();
        let hits = s.search("grenzwert", 595.0);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits.iter().filter(|h| h.kind == crate::search::HitKind::Heading).count(), 1);
        assert_eq!(s.search("Beweis", 595.0)[0].kind, crate::search::HitKind::Ink);
        assert!(s.search("Integral", 595.0).is_empty());
        s.set_heading_text(&h, "Satz 3").unwrap();
        assert_eq!(s.headings()[0].text, "Satz 3");
        assert!(s.undo().unwrap() && s.undo().unwrap());
        assert!(s.headings().is_empty());
        // Gone lines and typed text.
        s.set_index(&[], &["l2".into()]).unwrap();
        assert_eq!(s.index_lines().len(), 1);
        s.add_text_box(56.0, 400.0, 300.0, 12.0, "Übung zur Konvergenz").unwrap();
        assert_eq!(s.search("uebung", 595.0)[0].kind, crate::search::HitKind::Text);
        // Handwriting marked as a heading is found once, as the heading.
        s.add_heading("Grenzwert der Folge", &[a.clone(), b.clone()]).unwrap();
        let hits = s.search("folge", 595.0);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].kind, crate::search::HitKind::Heading);
    }

    #[test]
    fn plots_are_boxes_that_keep_their_settings() {
        let s = Sheet::create(1).unwrap();
        let mut p = Plot::centered(100.0, 200.0, 240.0, 160.0, 20.0, 0xFF22_2222, 1.2);
        for i in ["A = (1, 2)", "f(x) = x^2 - 1", "g(x) = sin(x)", "S = Schneide(f, g)", "a = Schieberegler(0, 5, 0.5)"] {
            p = p.add(i).unwrap();
        }
        p.objs[1].style.line = LineStyle::Dashed;
        p.objs[1].style.special = crate::plot::MARK_ZEROS;
        p.objs[2].style.label = LabelMode::NameValue;
        p.objs[2].style.caption = "Welle; hoch".into();
        p.objs[0].style.at = Some((0.25, 0.5));
        p.grid = true;
        p.pi = true;
        p.x_name = "t".into();
        p.snap = Snap::Grid;
        p.interactive = true;
        let id = s.add_plot(&p).unwrap();
        let got = s.plots();
        assert_eq!(got.len(), 1);
        let mut want = p.clone();
        want.id = id.clone();
        assert_eq!(got[0], want);
        // Not an image (nothing to fetch for it), but a box like one: moved, stretched, shifted.
        assert!(s.images().is_empty());
        s.transform(&[id.clone()], 10.0, 0.0, 0.5, 100.0, 200.0).unwrap();
        let q = &s.plots()[0];
        assert_eq!((q.x, q.y, q.w, q.h), (110.0, 200.0, 120.0, 80.0));
        s.stretch(&[id.clone()], 110.0, 200.0, 2.0, 1.0).unwrap();
        assert_eq!(s.plots()[0].w, 240.0);
        s.shift_below(150.0, 30.0).unwrap();
        assert_eq!(s.plots()[0].y, 230.0);
        // Edited in one step, undone in one.
        let e = s.plots()[0].remove(&s.plots()[0].objs[1].id);
        assert_eq!(e.objs.len(), 3, "f goes and the intersections with it");
        s.set_plot(&e).unwrap();
        assert_eq!(s.plots()[0].objs.len(), 3);
        s.undo().unwrap();
        assert_eq!(s.plots()[0].objs.len(), 6);
        // Its objects are found (each intersection is a point of its own).
        let hits = s.search("Schneide", 595.0);
        assert_eq!(hits.len(), 2);
        assert_eq!((hits[0].kind, hits[0].text.as_str()), (crate::search::HitKind::Plot, "S_1 = Schneide(f, g, 1)"));
        // Drawn as ink for the export; survives a reload; gone with remove.
        assert!(s.plot_strokes().len() > 20);
        let b = Sheet::load(2, &s.snapshot().unwrap()).unwrap();
        assert_eq!(b.plots()[0].objs, s.plots()[0].objs);
        s.remove(&[id]).unwrap();
        assert!(s.plots().is_empty());
        let mut bad = p.clone();
        bad.x_max = bad.x_min;
        assert!(s.add_plot(&bad).is_err());
    }

    #[test]
    fn plots_of_0_23_become_objects() {
        let s = Sheet::create(1).unwrap();
        let m = s.objects.insert_container("old", LoroMap::new()).unwrap();
        m.insert("kind", "plot").unwrap();
        for (k, v) in [("x", 10.0), ("y", 20.0), ("w", 240.0), ("h", 160.0), ("x0", -6.0), ("x1", 6.0), ("y0", -4.0), ("y1", 4.0), ("marks", 1.0)] {
            m.insert(k, v).unwrap();
        }
        m.insert("coords", true).unwrap();
        m.insert("fns", format!("x^2 - 1{SEP_FIELD}ffd02020{SEP_FIELD}dash{SEP_FIELD}-1;1;{SEP_ITEM}f'(x){SEP_FIELD}ff2020d0{SEP_FIELD}{SEP_FIELD}{SEP_ITEM}x = 2{SEP_FIELD}ff202020")).unwrap();
        m.insert("pts", format!("A{SEP_FIELD}1{SEP_FIELD}2")).unwrap();
        s.doc.commit();
        let p = &s.plots()[0];
        let defs: Vec<&str> = p.objs.iter().map(|o| o.def.as_str()).collect();
        assert_eq!(defs, vec!["f(x) = x^2 - 1", "g(x) = f'(x)", "h: x = 2", "fläche1 = Integral(f, -1, 1)", "A = (1, 2)"]);
        assert!(p.errors().iter().all(|e| e.is_none()), "{:?}", p.errors());
        assert_eq!(p.objs[0].style.line, LineStyle::Dashed);
        assert_eq!(p.objs[0].style.special, crate::plot::MARK_ZEROS);
        assert!(p.objs[0].style.coords);
    }

    #[test]
    fn stretching_keeps_the_pen_width_and_one_side() {
        let s = Sheet::create(1).unwrap();
        let p = |x: f32, y: f32| InkPoint { x, y, pressure: 0.5, t_ms: 0 };
        let brush = Brush { width: 2.0, thinning: 0.0, color: 0xFF000000, kind: 0 };
        let r = s.add_stroke(brush, &[p(100.0, 100.0), p(200.0, 100.0), p(200.0, 150.0), p(100.0, 150.0), p(100.0, 100.0)]).unwrap();
        let img = s.add_image("b", 100.0, 200.0, 100.0, 50.0).unwrap();
        // The right side pulled out: twice as wide, the left side stays.
        s.stretch(&[r.clone(), img.clone()], 100.0, 0.0, 2.0, 1.0).unwrap();
        let st = s.stroke(&r).unwrap().unwrap();
        assert_eq!(st.points[1].x, 300.0);
        assert_eq!(st.points[0].x, 100.0);
        assert_eq!(st.points[2].y, 150.0);
        assert_eq!(st.brush.width, 2.0);
        let i = s.images().into_iter().find(|i| i.id == img).unwrap();
        assert_eq!((i.x, i.w, i.h), (100.0, 200.0, 50.0));
        assert!(s.stretch(&[r], 0.0, 0.0, 0.0, 1.0).is_err());
    }

    #[test]
    fn space_below_a_line_moves_everything_under_it_in_one_step() {
        let s = Sheet::create(1).unwrap();
        let p = |x: f32, y: f32| InkPoint { x, y, pressure: 0.5, t_ms: 0 };
        let brush = Brush { width: 2.0, thinning: 0.0, color: 0xFF000000, kind: 0 };
        let above = s.add_stroke(brush, &[p(100.0, 100.0), p(200.0, 120.0)]).unwrap();
        let under = s.add_stroke(brush, &[p(100.0, 400.0), p(200.0, 420.0)]).unwrap();
        // Mostly above the line: stays (its middle is above).
        let across = s.add_stroke(brush, &[p(300.0, 240.0), p(300.0, 310.0)]).unwrap();
        let img = s.add_image("b", 50.0, 500.0, 100.0, 80.0).unwrap();
        let txt = s.add_text_box(56.0, 600.0, 200.0, 12.0, "Unten").unwrap();
        let b = s.below(300.0);
        assert!((395.0..400.0).contains(&b.top.unwrap()), "top of the stroke under the line (with its width): {b:?}");
        assert!(b.bottom.unwrap() > 600.0);
        assert_eq!(s.shift_below(300.0, 50.0).unwrap(), 3);
        let y0 = |id: &str| s.stroke(id).unwrap().unwrap().points[0].y;
        assert_eq!((y0(&above), y0(&under), y0(&across)), (100.0, 450.0, 240.0));
        assert_eq!(s.images().iter().find(|i| i.id == img).unwrap().y, 550.0);
        assert_eq!(s.text_boxes().iter().find(|t| t.id == txt).unwrap().y, 650.0);
        // One undo puts it all back.
        assert!(s.undo().unwrap());
        assert_eq!((y0(&under), s.images()[0].y, s.text_boxes()[0].y), (400.0, 500.0, 600.0));
    }

    #[test]
    fn space_right_of_a_line_moves_everything_there_in_one_step() {
        use crate::notebook::Axis;
        let s = Sheet::create(1).unwrap();
        let p = |x: f32, y: f32| InkPoint { x, y, pressure: 0.5, t_ms: 0 };
        let brush = Brush { width: 2.0, thinning: 0.0, color: 0xFF000000, kind: 0 };
        let left = s.add_stroke(brush, &[p(50.0, 100.0), p(120.0, 300.0)]).unwrap();
        let right = s.add_stroke(brush, &[p(300.0, 100.0), p(360.0, 120.0)]).unwrap();
        let img = s.add_image("b", 400.0, 500.0, 100.0, 80.0).unwrap();
        s.add_text_box(250.0, 600.0, 120.0, 12.0, "Rechts").unwrap();
        let b = s.beyond(Axis::Right, 200.0);
        assert_eq!(b.top, Some(250.0), "the text box is the leftmost thing right of the line");
        assert_eq!(b.bottom, Some(500.0));
        assert_eq!(s.shift_beyond(Axis::Right, 200.0, 40.0).unwrap(), 3);
        assert_eq!(s.stroke(&right).unwrap().unwrap().points[0].x, 340.0);
        assert_eq!(s.stroke(&right).unwrap().unwrap().points[0].y, 100.0, "only sideways");
        assert_eq!(s.stroke(&left).unwrap().unwrap().points[0].x, 50.0);
        assert_eq!(s.images().into_iter().find(|i| i.id == img).unwrap().x, 440.0);
        assert_eq!(s.text_boxes()[0].x, 290.0);
        // One step: undone in one go.
        assert!(s.undo().unwrap());
        assert_eq!(s.stroke(&right).unwrap().unwrap().points[0].x, 300.0);
        assert_eq!(s.images().into_iter().find(|i| i.id == img).unwrap().x, 400.0);
    }

    fn pts(x: f32, n: usize) -> Vec<InkPoint> {
        (0..n).map(|i| InkPoint { x: x + i as f32, y: 10.0 + i as f32 * 0.5, pressure: 0.5, t_ms: i as u32 * 5 }).collect()
    }

    #[test]
    fn add_cull_erase_recolor_transform() {
        let s = Sheet::create(7).unwrap();
        let a = s.add_stroke(Brush::default(), &pts(0.0, 20)).unwrap();
        let b = s.add_stroke(Brush::default(), &pts(500.0, 20)).unwrap();
        assert_eq!(s.strokes().len(), 2);
        let visible = s.strokes_in(Some(Rect::new(0.0, 0.0, 100.0, 100.0)));
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].id, a);
        s.recolor(std::slice::from_ref(&a), 0xFFD71921).unwrap();
        assert_eq!(s.stroke(&a).unwrap().unwrap().brush.color, 0xFFD71921);
        s.transform(std::slice::from_ref(&a), 10.0, 0.0, 2.0, 0.0, 0.0).unwrap();
        let moved = s.stroke(&a).unwrap().unwrap();
        assert!((moved.points[1].x - 12.0).abs() < 0.05, "{}", moved.points[1].x);
        assert!((moved.brush.width - 4.0).abs() < 1e-5);
        s.remove(&[b.clone(), "nope".into()]).unwrap();
        assert_eq!(s.len(), 1);
        assert!(s.stroke(&b).unwrap().is_none());
    }

    #[test]
    fn images_are_placed_moved_with_the_selection_and_removed() {
        let s = Sheet::create(5).unwrap();
        let id = s.add_image("ab12", 10.0, 20.0, 100.0, 50.0).unwrap();
        s.add_text_box(0.0, 0.0, 100.0, 12.0, "hi").unwrap();
        assert_eq!(s.images(), vec![ImageObj { id: id.clone(), blob: "ab12".into(), x: 10.0, y: 20.0, w: 100.0, h: 50.0, angle: 0.0 }]);
        // A later image lies on top (last).
        std::thread::sleep(std::time::Duration::from_millis(3));
        let top = s.add_image("cd34", 0.0, 0.0, 10.0, 10.0).unwrap();
        assert_eq!(s.images().last().map(|i| i.id.clone()), Some(top.clone()));
        s.remove(&[top]).unwrap();
        assert_eq!(s.text_boxes().len(), 1, "images are not text boxes");
        assert!(s.strokes().is_empty(), "nor strokes");
        s.transform(std::slice::from_ref(&id), 5.0, 0.0, 2.0, 10.0, 20.0).unwrap();
        let i = &s.images()[0];
        assert_eq!((i.x, i.y, i.w, i.h), (15.0, 20.0, 200.0, 100.0));
        s.place_image(&id, 0.0, 0.0, 30.0, 40.0).unwrap();
        assert_eq!((s.images()[0].w, s.images()[0].h), (30.0, 40.0));
        // Survives a round trip (sync) and goes with remove.
        let b = Sheet::load(6, &s.snapshot().unwrap()).unwrap();
        assert_eq!(b.images().len(), 1);
        s.remove(&[id]).unwrap();
        assert!(s.images().is_empty());
        assert!(s.add_image("x", 0.0, 0.0, 0.0, 10.0).is_err());
    }

    #[test]
    fn tapes_are_laid_found_erased_moved_with_space_and_synced() {
        let s = Sheet::create(5).unwrap();
        let line: Vec<InkPoint> = (0..=10).map(|i| InkPoint { x: 10.0 + i as f32 * 10.0, y: 100.0, pressure: 0.5, t_ms: i * 5 }).collect();
        s.add_stroke(Brush { width: 2.0, thinning: 0.0, color: 0xFF000000, kind: 0 }, &line).unwrap();
        let t = Tape::drawn(0.0, 100.0, 120.0, 102.0, 22.0, crate::tape::color_for(0xFF1E40AF)).unwrap();
        let a = s.add_tape(&t).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(3));
        let b = s.add_tape(&Tape { y0: 300.0, y1: 300.0, ..t }).unwrap();
        assert_eq!(s.tapes().iter().map(|t| t.id.clone()).collect::<Vec<_>>(), vec![a.clone(), b.clone()], "bottom to top");
        assert_eq!(s.tapes()[0].tape, t);
        assert_eq!(s.strokes().len(), 1, "a tape is no stroke");
        assert!(s.images().is_empty() && s.text_boxes().is_empty());
        assert_eq!(s.tape_at(60.0, 108.0, 0.0), Some(a.clone()));
        assert_eq!(s.tape_at(60.0, 200.0, 0.0), None);
        assert_eq!(s.tapes_on(&[(60.0, 280.0, 10.0)]), vec![b.clone()]);
        // Space inserted above the lower one moves only that one.
        s.shift_below(200.0, 50.0).unwrap();
        assert_eq!(s.tapes()[1].tape.y0, 350.0);
        assert_eq!(s.tapes()[0].tape.y0, 100.0);
        assert_eq!(s.beyond(crate::notebook::Axis::Down, 200.0).top, Some(350.0 - 11.0));
        // Other devices get it; undo takes it away; remove deletes it.
        let copy = Sheet::load(6, &s.snapshot().unwrap()).unwrap();
        assert_eq!(copy.tapes().len(), 2);
        let mark = s.version_mark();
        s.remove(std::slice::from_ref(&b)).unwrap();
        assert_eq!(s.tapes().len(), 1);
        assert!(!s.changes_since(&mark).unwrap().gone.is_empty());
        s.transform(std::slice::from_ref(&a), 10.0, 0.0, 1.0, 0.0, 0.0).unwrap();
        assert_eq!(s.tapes()[0].tape.x0, 10.0);
        assert!(s.add_tape(&Tape { w: f32::NAN, ..t }).is_err());
    }

    #[test]
    fn every_kind_of_selection_turns_scales_and_stretches() {
        use crate::tape::Tape;
        use std::f32::consts::FRAC_PI_2;
        let s = Sheet::create(8).unwrap();
        let line = s.add_stroke(Brush::default(), &[InkPoint { x: 0.0, y: 0.0, pressure: 0.5, t_ms: 0 }, InkPoint { x: 100.0, y: 0.0, pressure: 0.5, t_ms: 9 }]).unwrap();
        let img = s.add_image("b", 0.0, 0.0, 100.0, 40.0).unwrap();
        let txt = s.add_text_box(10.0, 10.0, 200.0, 14.0, "Hallo").unwrap();
        let tape = s.add_tape(&Tape { x0: 0.0, y0: 100.0, x1: 50.0, y1: 100.0, w: 20.0, color: 0xFFCCCCCC }).unwrap();
        let mut plot = crate::plot::Plot::centered(0.0, 200.0, 100.0, 60.0, 20.0, 0xFF000000, 1.0);
        plot.id = s.add_plot(&plot).unwrap();
        let all = vec![line.clone(), img.clone(), txt.clone(), tape.clone(), plot.id.clone()];
        // The lasso takes them all (pictures, text boxes, tapes and graphs too).
        let around = [-20.0, -20.0, 300.0, -20.0, 300.0, 300.0, -20.0, 300.0];
        let mut taken = s.lasso_all(&around);
        taken.sort();
        let mut want = all.clone();
        want.sort();
        assert_eq!(taken, want);
        // A quarter turn clockwise about the origin.
        s.spin(&all, 0.0, 0.0, 0.0, 1.0).unwrap();
        let i = &s.images()[0];
        assert!((i.angle - FRAC_PI_2).abs() < 1e-4, "the picture turned: {i:?}");
        assert!((i.turned().middle().0 + 20.0).abs() < 1e-3 && (i.turned().middle().1 - 50.0).abs() < 1e-3, "about the origin: {:?}", i.turned().middle());
        let t = s.text_box(&txt).unwrap();
        assert!((t.x + 10.0).abs() < 1e-3 && (t.y - 10.0).abs() < 1e-3 && (t.angle - FRAC_PI_2).abs() < 1e-4, "text turns about its corner: {t:?}");
        let tp = &s.tapes()[0].tape;
        assert!((tp.x0 + 100.0).abs() < 1e-3 && tp.y0.abs() < 1e-3 && (tp.y1 - 50.0).abs() < 1e-3, "tape through its ends: {tp:?}");
        let p = &s.plots()[0];
        assert!((p.angle - FRAC_PI_2).abs() < 1e-4);
        // Its ink turns with it (what the PDF export draws).
        let ink = crate::plot::render_turned(p);
        let b = ink.iter().flat_map(|(_, pts)| pts.iter()).fold(Rect::EMPTY, |r, q| r.include(q.x, q.y));
        assert!(b.width() < b.height(), "drawn standing: {b:?}");
        // set_plot (the graph's editor) leaves the angle alone.
        s.set_plot(&crate::plot::Plot { angle: 0.0, ..p.clone() }).unwrap();
        assert!((s.plots()[0].angle - FRAC_PI_2).abs() < 1e-4);
        // Scaled about the origin: text grows, the picture keeps its angle.
        s.transform(&all, 0.0, 0.0, 2.0, 0.0, 0.0).unwrap();
        let t = s.text_box(&txt).unwrap();
        assert!((t.size - 28.0).abs() < 1e-3 && (t.w - 400.0).abs() < 1e-3);
        assert!((s.images()[0].angle - FRAC_PI_2).abs() < 1e-4 && (s.images()[0].w - 200.0).abs() < 1e-3);
        // The box around the selection holds the turned picture standing.
        let r = s.bounds_of(std::slice::from_ref(&img));
        assert!((r.width() - 80.0).abs() < 1e-2 && (r.height() - 200.0).abs() < 1e-2, "{r:?}");
        // Stretched down: the standing picture gets longer (its width).
        s.stretch(std::slice::from_ref(&img), 0.0, 0.0, 1.0, 2.0).unwrap();
        assert!((s.images()[0].w - 400.0).abs() < 1e-2 && (s.images()[0].h - 80.0).abs() < 1e-2);
        // Older data (no angle) reads upright; turning back to upright keeps a 0 stored.
        s.spin(std::slice::from_ref(&img), 0.0, 0.0, 0.0, -1.0).unwrap();
        assert_eq!(s.images()[0].angle, 0.0);
    }

    #[test]
    fn a_turned_page_takes_everything_on_it_along_and_four_turns_bring_it_back() {
        use crate::tape::Tape;
        let s = Sheet::create(8).unwrap();
        let (w, h) = (595.0, 842.0);
        let st = s.add_stroke(Brush::default(), &[InkPoint { x: 10.0, y: 20.0, pressure: 0.5, t_ms: 0 }, InkPoint { x: 110.0, y: 20.0, pressure: 0.5, t_ms: 9 }]).unwrap();
        let img = s.add_image("b", 100.0, 100.0, 80.0, 40.0).unwrap();
        s.add_text_box(56.0, 300.0, 200.0, 12.0, "Text").unwrap();
        s.add_tape(&Tape { x0: 50.0, y0: 600.0, x1: 150.0, y1: 600.0, w: 20.0, color: 1 }).unwrap();
        // A quarter turn: the page is 842 × 595 now; (10, 20) goes to (842 − 20, 10).
        assert_eq!(s.turn_page(1, w, h).unwrap(), 4);
        let p0 = s.stroke(&st).unwrap().unwrap().points[0];
        assert!((p0.x - 822.0).abs() < 0.05 && (p0.y - 10.0).abs() < 0.05, "{p0:?}");
        assert!(s.outside(h, w).is_empty(), "everything is on the turned page");
        let i = s.images().into_iter().find(|i| i.id == img).unwrap();
        assert!((i.angle - std::f32::consts::FRAC_PI_2).abs() < 1e-4);
        // No step of the sheet's undo (the app turns back): undo would take back the stroke.
        s.turn_page(3, h, w).unwrap();
        assert!((s.stroke(&st).unwrap().unwrap().points[0].x - 10.0).abs() < 0.05, "turned back");
        // Four quarter turns: everything where it was, upright.
        let (mut pw, mut ph) = (w, h);
        for _ in 0..4 {
            s.turn_page(1, pw, ph).unwrap();
            (pw, ph) = (ph, pw);
        }
        let p = s.stroke(&st).unwrap().unwrap().points[0];
        assert!((p.x - 10.0).abs() < 0.05 && (p.y - 20.0).abs() < 0.05, "{p:?}");
        let i = s.images().into_iter().find(|i| i.id == img).unwrap();
        assert!(i.angle == 0.0 && (i.x - 100.0).abs() < 1e-2 && (i.y - 100.0).abs() < 1e-2, "{i:?}");
        let t = &s.text_boxes()[0];
        assert!(t.angle == 0.0 && (t.x - 56.0).abs() < 1e-2 && (t.y - 300.0).abs() < 1e-2);
    }

    #[test]
    fn undo_after_a_page_turned_and_back_takes_back_the_stroke_not_the_turn() {
        let s = Sheet::create(8).unwrap();
        let (w, h) = (595.0, 842.0);
        let old = s.add_stroke(Brush::default(), &[InkPoint { x: 10.0, y: 20.0, pressure: 0.5, t_ms: 0 }, InkPoint { x: 110.0, y: 20.0, pressure: 0.5, t_ms: 9 }]).unwrap();
        let new = s.add_stroke(Brush::default(), &[InkPoint { x: 10.0, y: 300.0, pressure: 0.5, t_ms: 0 }, InkPoint { x: 110.0, y: 300.0, pressure: 0.5, t_ms: 9 }]).unwrap();
        // Turned, then turned back (the app's undo of the turn): neither is a sheet undo step.
        s.turn_page(1, w, h).unwrap();
        s.turn_page(3, h, w).unwrap();
        assert!(s.undo().unwrap(), "the last stroke is taken back");
        assert!(s.stroke(&new).unwrap().is_none());
        let p = s.stroke(&old).unwrap().unwrap().points[0];
        assert!((p.x - 10.0).abs() < 0.05 && (p.y - 20.0).abs() < 0.05, "the page is upright, the older stroke where it was: {p:?}");
        assert!(s.redo().unwrap());
        assert!(s.stroke(&new).unwrap().is_some(), "redo brings the stroke again");
        // Turned and its stroke undone: the undo goes to the stroke, the page stays turned.
        s.turn_page(1, w, h).unwrap();
        assert!(s.undo().unwrap());
        assert!(s.stroke(&new).unwrap().is_none());
        let p = s.stroke(&old).unwrap().unwrap().points[0];
        assert!((p.x - (h - 20.0)).abs() < 0.05, "still turned: {p:?}");
    }

    #[test]
    fn spin_turns_and_stretches_about_an_end_keeping_the_width() {
        let s = Sheet::create(8).unwrap();
        // A line from (10, 10) to (20, 10).
        let line: Vec<InkPoint> = (0..=10).map(|i| InkPoint { x: 10.0 + i as f32, y: 10.0, pressure: 0.5, t_ms: i * 5 }).collect();
        let a = s.add_stroke(Brush::default(), &line).unwrap();
        let w = s.stroke(&a).unwrap().unwrap().brush.width;
        // Its end dragged from (20, 10) to (10, 30): turned 90° and twice as long, about the start.
        let (ax, ay) = (10.0f32, 10.0f32);
        let (ox, oy) = (20.0 - ax, 10.0 - ay);
        let (nx, ny) = (10.0 - ax, 30.0 - ay);
        let d = ox * ox + oy * oy;
        let (re, im) = ((nx * ox + ny * oy) / d, (ny * ox - nx * oy) / d);
        s.spin(std::slice::from_ref(&a), ax, ay, re, im).unwrap();
        let st = s.stroke(&a).unwrap().unwrap();
        let (f, l) = (st.points[0], st.points[st.points.len() - 1]);
        assert!((f.x - 10.0).abs() < 0.05 && (f.y - 10.0).abs() < 0.05, "start stays: {f:?}");
        assert!((l.x - 10.0).abs() < 0.05 && (l.y - 30.0).abs() < 0.05, "end follows: {l:?}");
        assert_eq!(st.brush.width, w, "the width stays");
        assert!(s.spin(std::slice::from_ref(&a), 0.0, 0.0, 0.0, 0.0).is_err());
    }

    #[test]
    fn undo_redo_hit_test_and_lasso() {
        let s = Sheet::create(9).unwrap();
        let a = s.add_stroke(Brush::default(), &pts(0.0, 20)).unwrap();
        let b = s.add_stroke(Brush::default(), &pts(200.0, 20)).unwrap();
        assert_eq!(s.hit_test(10.0, 15.0, 3.0), vec![a.clone()]);
        assert!(s.hit_test(100.0, 100.0, 3.0).is_empty());
        let poly = [-10.0, -10.0, 60.0, -10.0, 60.0, 60.0, -10.0, 60.0];
        assert_eq!(s.lasso(&poly), vec![a.clone()]);

        s.remove(std::slice::from_ref(&a)).unwrap();
        assert_eq!(s.len(), 1);
        assert!(s.undo().unwrap());
        assert_eq!(s.len(), 2, "undo brings the erased stroke back");
        assert!(s.redo().unwrap());
        assert_eq!(s.len(), 1);
        assert!(s.undo().unwrap());
        assert!(s.undo().unwrap()); // undo adding b
        assert!(s.stroke(&b).unwrap().is_none());
        assert!(s.can_redo());
    }

    fn line(x0: f32, x1: f32, y: f32) -> Vec<InkPoint> {
        (0..=10).map(|i| InkPoint { x: x0 + (x1 - x0) * i as f32 / 10.0, y, pressure: 0.5, t_ms: i * 8 }).collect()
    }

    #[test]
    fn text_page_body_merges_and_shows_as_a_box() {
        let a = Sheet::create(12).unwrap();
        assert!(a.text_boxes_with_body(595.0).is_empty());
        a.set_page_text("# Mitschrift\n\nErster Absatz").unwrap();
        let b = Sheet::load(13, &a.snapshot().unwrap()).unwrap();
        a.set_page_text("# Mitschrift V08\n\nErster Absatz").unwrap();
        b.set_page_text("# Mitschrift\n\nErster Absatz\n\n- Punkt").unwrap();
        a.import(&b.updates_since(&a.version()).unwrap()).unwrap();
        assert_eq!(a.page_text(), "# Mitschrift V08\n\nErster Absatz\n\n- Punkt");
        let boxes = a.text_boxes_with_body(595.0);
        assert_eq!((boxes[0].id.as_str(), boxes[0].w), (BODY_ID, 483.0));
        assert!(a.strokes().is_empty() && a.text_boxes().is_empty(), "the body is neither a stroke nor a box");
    }

    #[test]
    fn text_boxes_store_edit_move_and_merge_concurrent_typing() {
        let a = Sheet::create(10).unwrap();
        a.add_stroke(Brush::default(), &pts(0.0, 5)).unwrap();
        let id = a.add_text_box(50.0, 80.0, 300.0, 14.0, "# Satz\nDer Mittelwertsatz").unwrap();
        assert_eq!(a.strokes().len(), 1, "text boxes are not strokes");
        let tb = &a.text_boxes()[0];
        assert_eq!((tb.x, tb.y, tb.w, tb.size, tb.text.as_str()), (50.0, 80.0, 300.0, 14.0, "# Satz\nDer Mittelwertsatz"));
        a.place_text_box(&id, 60.0, 90.0, 250.0, 16.0).unwrap();
        assert_eq!(a.text_boxes()[0].w, 250.0);
        // Another device types at the end while this one fixes the start: both survive.
        let b = Sheet::load(11, &a.snapshot().unwrap()).unwrap();
        a.set_text(&id, "# Satz 4.2\nDer Mittelwertsatz").unwrap();
        b.set_text(&id, "# Satz\nDer Mittelwertsatz der Differentialrechnung").unwrap();
        a.import(&b.updates_since(&a.version()).unwrap()).unwrap();
        assert_eq!(a.text_boxes()[0].text, "# Satz 4.2\nDer Mittelwertsatz der Differentialrechnung");
        a.remove(&[id]).unwrap();
        assert!(a.text_boxes().is_empty());
    }

    #[test]
    fn area_eraser_cuts_a_line_in_two_and_undoes_in_one_step() {
        let s = Sheet::create(4).unwrap();
        s.add_stroke(Brush { width: 2.0, ..Brush::default() }, &line(0.0, 100.0, 50.0)).unwrap();
        s.add_stroke(Brush::default(), &line(0.0, 100.0, 200.0)).unwrap(); // far away: untouched
        // A vertical swipe through x = 50.
        let changed = s.erase_area(&[(50.0, 0.0, 5.0), (50.0, 100.0, 5.0)]).unwrap();
        assert_eq!(changed, 1);
        let mut pieces: Vec<Stroke> = s.strokes().into_iter().filter(|st| st.bounds.y0 < 100.0).collect();
        pieces.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
        assert_eq!(pieces.len(), 2, "cut in the middle: two pieces");
        assert!(pieces[0].points.last().unwrap().x < 46.0 && pieces[1].points[0].x > 54.0, "gap where the eraser went");
        assert_eq!(s.len(), 3);
        assert!(s.undo().unwrap());
        assert_eq!(s.len(), 2, "one undo restores the whole line");
    }

    #[test]
    fn scribbling_out_deletes_and_cuts_in_one_step() {
        let s = Sheet::create(6).unwrap();
        let small = s.add_stroke(Brush::default(), &line(46.0, 54.0, 48.0)).unwrap();
        let long = s.add_stroke(Brush::default(), &line(0.0, 100.0, 52.0)).unwrap();
        let far = s.add_stroke(Brush::default(), &line(0.0, 100.0, 300.0)).unwrap();
        s.add_image("blob", 200.0, 0.0, 40.0, 30.0).unwrap();
        // What a scribble over (50, 50) sees: the two strokes there, not the far ones.
        let near: Vec<String> = s.scribble_targets(Rect::new(40.0, 40.0, 60.0, 60.0)).into_iter().map(|t| t.id).collect();
        assert!(near.contains(&small) && near.contains(&long) && !near.contains(&far) && near.len() == 2, "{near:?}");
        let v = scribble::Verdict { delete: vec![small.clone()], cut: vec![long.clone()], path: vec![(50.0, 40.0, 4.0), (50.0, 60.0, 4.0)] };
        assert_eq!(s.scribble_out(&v).unwrap(), 2);
        assert!(s.stroke(&small).unwrap().is_none() && s.stroke(&long).unwrap().is_none());
        let pieces: Vec<Stroke> = s.strokes().into_iter().filter(|st| st.bounds.y0 < 100.0).collect();
        assert_eq!(pieces.len(), 2, "the long line keeps both ends");
        assert!(s.undo().unwrap());
        assert!(s.stroke(&small).unwrap().is_some() && s.stroke(&long).unwrap().is_some(), "one undo brings both back");
        assert_eq!(s.strokes().len(), 3);
    }

    #[test]
    fn add_strokes_is_one_step_and_hit_path_finds_crossed_strokes() {
        let s = Sheet::create(5).unwrap();
        let ids = s.add_strokes(&[(Brush::default(), line(0.0, 50.0, 10.0)), (Brush::default(), line(0.0, 50.0, 80.0))]).unwrap();
        assert_eq!(ids.len(), 2);
        let crossed = s.hit_path(&[(25.0, 0.0), (25.0, 20.0)], 2.0);
        assert_eq!(crossed, vec![ids[0].clone()]);
        assert!(s.undo().unwrap());
        assert!(s.is_empty(), "both strokes were one edit");
    }

    #[test]
    fn dashed_pens_keep_their_dash() {
        let s = Sheet::create(3).unwrap();
        let id = s.add_stroke(Brush::default().with_dash(ink::DASH_DOTTED), &pts(0.0, 5)).unwrap();
        let b = s.stroke(&id).unwrap().unwrap().brush;
        assert_eq!((b.base_kind(), b.dash()), (ink::KIND_PEN, ink::DASH_DOTTED));
    }

    #[test]
    fn pencil_kind_round_trips_and_pen_stays_v1() {
        let s = Sheet::create(3).unwrap();
        let pen = s.add_stroke(Brush::default(), &pts(0.0, 5)).unwrap();
        let pencil = s.add_stroke(Brush { kind: ink::KIND_PENCIL, ..Brush::default() }, &pts(50.0, 5)).unwrap();
        assert_eq!(s.stroke(&pen).unwrap().unwrap().brush.kind, ink::KIND_PEN);
        assert_eq!(s.stroke(&pencil).unwrap().unwrap().brush.kind, ink::KIND_PENCIL);
        assert_eq!(encode_stroke(&Brush::default(), &pts(0.0, 3))[0], STROKE_V1, "plain strokes keep the old format");
    }

    #[test]
    fn undo_never_reverts_a_peer() {
        let a = Sheet::create(1).unwrap();
        let b = Sheet::load(2, &a.snapshot().unwrap()).unwrap();
        b.add_stroke(Brush::default(), &pts(0.0, 5)).unwrap();
        a.import(&b.updates_since(&a.version()).unwrap()).unwrap();
        assert_eq!(a.len(), 1);
        assert!(!a.undo().unwrap(), "nothing of A's own to undo");
        assert_eq!(a.len(), 1);
    }

    #[test]
    fn two_devices_draw_and_erase_concurrently() {
        let a = Sheet::create(1).unwrap();
        let shared = a.add_stroke(Brush::default(), &pts(0.0, 10)).unwrap();
        let b = Sheet::load(2, &a.snapshot().unwrap()).unwrap();
        a.add_stroke(Brush::default(), &pts(50.0, 10)).unwrap();
        b.add_stroke(Brush::default(), &pts(90.0, 10)).unwrap();
        b.remove(std::slice::from_ref(&shared)).unwrap();
        let (va, vb) = (a.version(), b.version());
        a.import(&b.updates_since(&va).unwrap()).unwrap();
        b.import(&a.updates_since(&vb).unwrap()).unwrap();
        let ids = |s: &Sheet| {
            let mut v: Vec<String> = s.strokes().into_iter().map(|s| s.id).collect();
            v.sort();
            v
        };
        assert_eq!(ids(&a), ids(&b));
        assert_eq!(ids(&a).len(), 2);
    }

    #[test]
    fn what_ocr_read_before_the_upright_boxes_is_read_again() {
        let s = Sheet::create(1).unwrap();
        assert_eq!(s.pdf_ocr(), None, "never read");
        s.set_pdf_ocr(&[("Folie".into(), Rect::new(1.0, 2.0, 3.0, 4.0))]).unwrap();
        assert_eq!(s.pdf_ocr().map(|l| l.len()), Some(1));
        // Stored without a version (development builds before the fix): read again.
        let old = Sheet::create(1).unwrap();
        let m = old.ocr_map();
        m.insert("lines", format!("Folie{SEP_FIELD}1,2,3,4")).unwrap();
        m.insert("done", true).unwrap();
        old.doc.commit();
        assert_eq!(old.pdf_ocr(), None);
    }
}
