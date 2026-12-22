//! Notebook-level PDF operations shared by the apps (Android through n0te-ffi, the laptop app
//! directly): import a PDF as sheets, and turn a notebook's sheets into export pages.

use std::collections::{HashMap, HashSet};

use n0te_core::ink::{self, Brush, InkPoint, Rect};
pub use n0te_core::notebook::ExportOrder;
use n0te_core::notebook::{Background, Notebook, OutlineRow, SheetSpec};
use n0te_core::sheet;
use n0te_core::store::{Library, blob_id};

use crate::worker::{ExportSheet, PdfWorker, SheetSource, priority};
use crate::{Error, PageSize, Result};

/// Margin around the strokes of a board (infinite sheet) when it is exported as a page.
pub const BOARD_MARGIN: f32 = 24.0;
/// Largest exported page side in points (PDF's limit); bigger boards are scaled down.
const MAX_PAGE: f32 = 14_400.0;

/// A sheet created by [`import_pdf`].
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedSheet {
    pub node: String,
    pub sheet_id: String,
    /// Page index in the PDF (0-based).
    pub page: u32,
    pub size: PageSize,
}

/// A PDF stored in the library by [`store_pdf`], ready to become sheets.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredPdf {
    pub blob: String,
    pub pages: Vec<PageSize>,
}

/// Imports a PDF: [`store_pdf`] then [`add_pdf_sheets`]. The notebook is not saved.
pub fn import_pdf(lib: &Library, nb: &Notebook, worker: &PdfWorker, bytes: Vec<u8>, parent: Option<&str>, index: usize) -> Result<Vec<ImportedSheet>> {
    add_pdf_sheets(nb, &store_pdf(lib, worker, bytes)?, parent, index)
}

/// Checks that pdfium can open the PDF, stores the bytes as a blob and returns its id and page
/// sizes. The document stays open on the worker under its blob id, so the first tiles need no
/// reload. Needs no notebook (apps call it without holding their notebook lock).
pub fn store_pdf(lib: &Library, worker: &PdfWorker, bytes: Vec<u8>) -> Result<StoredPdf> {
    let blob = blob_id(&bytes);
    let (key, copy) = (blob.clone(), bytes.clone());
    let pages = worker.call(priority::INTERACTIVE, move |docs| docs.insert(&key, copy)?.page_sizes())??;
    if pages.is_empty() {
        return Err(Error::Invalid("the PDF has no pages".into()));
    }
    lib.put_blob(&bytes)?;
    Ok(StoredPdf { blob, pages })
}

/// How a PDF's pages go into the notebook when its table of contents becomes groups (see
/// [`chapters`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    /// A page, titled when an entry of the table of contents opens it alone.
    Page { page: u32, title: Option<String> },
    /// A chapter of several pages: a group.
    Group { title: String, parts: Vec<Part> },
}

/// The PDF's pages as chapters, from its table of contents, `depth` levels deep (1: chapters,
/// 2: their sections too). An entry's chapter runs from its page to the next entry's; one of a
/// single page becomes that page's title rather than a group (decks with an entry per slide stay
/// pages). Pages before the first entry stay loose; entries without a page are skipped.
pub fn chapters(outline: &[crate::OutlineEntry], pages: u32, depth: usize) -> Vec<Part> {
    plan(outline, 0, pages, depth)
}

fn plan(entries: &[crate::OutlineEntry], from: u32, to: u32, depth: usize) -> Vec<Part> {
    let loose = |a: u32, b: u32| (a..b).map(|page| Part::Page { page, title: None }).collect::<Vec<_>>();
    let mut es: Vec<(u32, &crate::OutlineEntry)> = entries.iter().filter_map(|e| e.page.filter(|&p| p >= from && p < to).map(|p| (p, e))).collect();
    if depth == 0 || es.is_empty() {
        return loose(from, to);
    }
    es.sort_by_key(|e| e.0);
    // Several entries on one page: the first one owns it.
    es.dedup_by_key(|e| e.0);
    let mut out = loose(from, es[0].0);
    for (i, &(start, e)) in es.iter().enumerate() {
        let end = es.get(i + 1).map_or(to, |n| n.0);
        let title = if e.title.is_empty() { "Kapitel".to_string() } else { e.title.clone() };
        if end - start <= 1 {
            out.push(Part::Page { page: start, title: Some(title) });
        } else {
            out.push(Part::Group { title, parts: plan(&e.children, start, end, depth - 1) });
        }
    }
    out
}

/// Imports a PDF with its table of contents as groups ([`chapters`], `depth` levels): pages of
/// a chapter go into a group named after it. Without a table of contents (or `depth` 0) like
/// [`import_pdf`]. The notebook is not saved.
pub fn import_pdf_chapters(lib: &Library, nb: &Notebook, worker: &PdfWorker, bytes: Vec<u8>, parent: Option<&str>, index: usize, depth: usize) -> Result<Vec<ImportedSheet>> {
    let pdf = store_pdf(lib, worker, bytes)?;
    let key = pdf.blob.clone();
    let outline = if depth == 0 { Vec::new() } else { worker.call(priority::INTERACTIVE, move |docs| docs.get(&key).map(|d| d.outline())).ok().and_then(|r| r.ok()).unwrap_or_default() };
    add_pdf_parts(nb, &pdf, &chapters(&outline, pdf.pages.len() as u32, depth), parent, index)
}

/// Adds `pdf`'s pages as `parts` (groups and titled pages), starting at `index` under `parent`.
pub fn add_pdf_parts(nb: &Notebook, pdf: &StoredPdf, parts: &[Part], parent: Option<&str>, index: usize) -> Result<Vec<ImportedSheet>> {
    let mut out = Vec::with_capacity(pdf.pages.len());
    place(nb, pdf, parts, parent, index, &mut out)?;
    Ok(out)
}

fn place(nb: &Notebook, pdf: &StoredPdf, parts: &[Part], parent: Option<&str>, mut index: usize, out: &mut Vec<ImportedSheet>) -> Result<()> {
    for part in parts {
        match part {
            Part::Page { page, title } => {
                let Some(&size) = pdf.pages.get(*page as usize) else { continue };
                let spec = SheetSpec { width: size.width, height: size.height, background: Background::Blank, spacing: 20.0, pdf: Some((pdf.blob.clone(), *page)), gaps: Vec::new(), turns: 0, web: None };
                let (node, sheet_id) = nb.add_sheet(parent, index, &spec)?;
                if let Some(t) = title {
                    nb.set_title_of(&node, t)?;
                }
                out.push(ImportedSheet { node, sheet_id, page: *page, size });
            }
            Part::Group { title, parts } => {
                let g = nb.add_group(parent, index, title)?;
                place(nb, pdf, parts, Some(&g), 0, out)?;
            }
        }
        index = index.saturating_add(1);
    }
    Ok(())
}

/// Adds one sheet per page of `pdf`, `SheetSpec { width, height: page size, pdf: Some((blob,
/// page)) }`, starting at `index` under `parent` (`None` = main column, else a group node).
pub fn add_pdf_sheets(nb: &Notebook, pdf: &StoredPdf, parent: Option<&str>, index: usize) -> Result<Vec<ImportedSheet>> {
    let mut out = Vec::with_capacity(pdf.pages.len());
    for (i, &size) in pdf.pages.iter().enumerate() {
        let spec = SheetSpec { width: size.width, height: size.height, background: Background::Blank, spacing: 20.0, pdf: Some((pdf.blob.clone(), i as u32)), gaps: Vec::new(), turns: 0, web: None };
        let (node, sheet_id) = nb.add_sheet(parent, index.saturating_add(i), &spec)?;
        out.push(ImportedSheet { node, sheet_id, page: i as u32, size });
    }
    Ok(out)
}

/// The pages for exporting `nb`: every sheet in reading order (groups expanded; per main sheet
/// its left side sheets outermost first, the sheet, its right side sheets), or only the
/// `selected` sheet ids, still in reading order (an id not in the notebook is an error).
/// [`export_sheets_with_images`] can put the side sheets at the end instead ([`ExportOrder`]).
///
/// PDF sheets become their PDF page (split at space inserted into it, `SheetSpec::gaps`),
/// fixed-size sheets blank pages of their size, boards a page around their strokes
/// ([`BOARD_MARGIN`]); empty boards are left out. `strokes` returns a
/// sheet's strokes (apps prefer an open, possibly unsaved sheet over the stored one).
pub fn export_sheets(nb: &Notebook, selected: Option<&[String]>, mut strokes: impl FnMut(&str) -> Result<Vec<sheet::Stroke>>) -> Result<Vec<ExportSheet>> {
    export_sheets_with_text(nb, selected, |id| Ok((strokes(id)?, Vec::new())))
}

/// [`export_sheets`] with each sheet's text boxes too (`content` returns strokes and boxes).
pub fn export_sheets_with_text(nb: &Notebook, selected: Option<&[String]>, mut content: impl FnMut(&str) -> Result<(Vec<sheet::Stroke>, Vec<sheet::TextBox>)>) -> Result<Vec<ExportSheet>> {
    export_sheets_with_images(nb, selected, ExportOrder::Inline, |id| content(id).map(|(s, t)| (s, t, Vec::new())), |_| None)
}

/// [`export_sheets_with_text`] with each sheet's images too: `content` also returns the images,
/// `blob` their bytes (JPEG is embedded; images whose bytes are missing are left out). `order`:
/// side sheets right after their main sheet, or all of them at the end (in their main sheets'
/// order, left ones before right ones; boards stay where they are, like every main sheet).
pub fn export_sheets_with_images(
    nb: &Notebook,
    selected: Option<&[String]>,
    order: ExportOrder,
    mut content: impl FnMut(&str) -> Result<(Vec<sheet::Stroke>, Vec<sheet::TextBox>, Vec<sheet::ImageObj>)>,
    blob: impl Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<ExportSheet>> {
    Ok(export_sheets_with_links(nb, selected, order, |id| content(id).map(|(s, t, i)| (s, t, i, Vec::new())), blob)?.0)
}

/// pkg2 V: [`export_sheets_with_images`] with each sheet's web links too (`content` also returns
/// them: box in page points, address): the links of each exported page, in page order, where
/// they are on it (a board's moved and scaled like its content) — for
/// [`crate::ink_writer::add_links_and_files`].
pub fn export_sheets_with_links(
    nb: &Notebook,
    selected: Option<&[String]>,
    order: ExportOrder,
    mut content: impl FnMut(&str) -> Result<(Vec<sheet::Stroke>, Vec<sheet::TextBox>, Vec<sheet::ImageObj>, Vec<([f32; 4], String)>)>,
    blob: impl Fn(&str) -> Option<Vec<u8>>,
) -> Result<(Vec<ExportSheet>, Vec<Vec<crate::ink_writer::PageLink>>)> {
    let mut page_links: Vec<Vec<crate::ink_writer::PageLink>> = Vec::new();
    let mut specs: HashMap<String, SheetSpec> = HashMap::new();
    for row in nb.outline(true) {
        if let OutlineRow::Sheet { sheet_id, spec, left, right, .. } = row {
            specs.insert(sheet_id, spec);
            for s in left.into_iter().chain(right) {
                specs.insert(s.sheet_id, s.spec);
            }
        }
    }
    let order_by = order;
    let order = nb.sheet_order_by(order);
    let ids: Vec<String> = match selected {
        None => order,
        Some(sel) => {
            if let Some(missing) = sel.iter().find(|s| !specs.contains_key(s.as_str())) {
                return Err(Error::Invalid(format!("no sheet {missing} in this notebook")));
            }
            let want: HashSet<&str> = sel.iter().map(String::as_str).collect();
            if order_by == ExportOrder::AsListed {
                // As listed (dragged by hand in "Seiten teilen"), each once.
                let mut seen: HashSet<&str> = HashSet::new();
                sel.iter().filter(|id| seen.insert(id.as_str())).cloned().collect()
            } else {
                order.into_iter().filter(|id| want.contains(id.as_str())).collect()
            }
        }
    };
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        let spec = &specs[&id];
        let (strokes, boxes, imgs, links) = content(&id)?;
        let mut links: Vec<crate::ink_writer::PageLink> = links.into_iter().map(|(rect, uri)| crate::ink_writer::PageLink { rect, uri }).collect();
        let mut images: Vec<crate::ink_writer::PdfImage> =
            imgs.into_iter().filter_map(|i| blob(&i.blob).map(|jpeg| crate::ink_writer::PdfImage { jpeg, x: i.x, y: i.y, w: i.w, h: i.h, angle: i.angle })).collect();
        let mut ink: Vec<(Vec<InkPoint>, Brush)> = strokes.into_iter().map(|s| (s.points, s.brush)).collect();
        let mut texts: Vec<crate::text_layout::PdfText> = boxes.into_iter().filter(|t| !t.text.trim().is_empty()).map(|t| crate::text_layout::PdfText { x: t.x, y: t.y, w: t.w, size: t.size, text: t.text, angle: t.angle }).collect();
        let mut paper = (spec.pdf.is_none() && !spec.is_board()).then_some(crate::ink_writer::Paper { background: spec.background, spacing: spec.spacing, origin: (0.0, 0.0) });
        // A live web page: its last picture (among the images, first) and its address in a
        // strip under it (the page a little taller than its format).
        if let Some(url) = spec.web.as_ref().filter(|_| spec.is_web()) {
            paper = None;
            texts.push(crate::text_layout::PdfText { x: 8.0, y: spec.height + 4.0, w: (spec.width - 16.0).max(40.0), size: 8.0, text: url.clone(), angle: 0.0 });
        }
        let source = match &spec.pdf {
            Some((blob, page)) => SheetSource::Pdf { doc: blob.clone(), page: *page },
            None if spec.is_web() => SheetSource::Blank { width: spec.width, height: spec.height + WEB_CAPTION },
            None if !spec.is_board() => SheetSource::Blank { width: spec.width, height: spec.height },
            None => match board_page(&mut ink, &mut texts, &mut images) {
                Some(b) => {
                    for l in &mut links {
                        let [x0, y0, x1, y1] = l.rect;
                        l.rect = [b.origin.0 + x0 * b.scale, b.origin.1 + y0 * b.scale, b.origin.0 + x1 * b.scale, b.origin.1 + y1 * b.scale];
                    }
                    // Its dots, as on screen (a board always shows dots), moved and scaled with it.
                    let step = if spec.spacing < 4.0 { 24.0 } else { spec.spacing };
                    paper = Some(crate::ink_writer::Paper { background: Background::Dots, spacing: step * b.scale, origin: b.origin });
                    SheetSource::Blank { width: b.width, height: b.height }
                }
                None => continue,
            },
        };
        // Space inserted into a PDF page splits its PDF; other pages are simply as long as they are.
        let gaps = if spec.pdf.is_some() { spec.gaps.clone() } else { Vec::new() };
        out.push(ExportSheet { source, strokes: ink, paper, texts, images, gaps, turns: spec.turns });
        page_links.push(links);
    }
    Ok((out, page_links))
}

/// pkg2 V: the videos an export attaches: with `attach`, the local copy of each video whose
/// frame is on an exported page (`links` carries those frames as "n0te-frame:<video>" marks:
/// they are taken out here), named after the video; with `playable` it plays in its first
/// frame's place. Videos without a local copy here are left out.
pub fn video_attachments(lib: &n0te_core::store::Library, nb: &Notebook, links: &mut [Vec<crate::ink_writer::PageLink>], attach: bool, playable: bool) -> Vec<crate::ink_writer::Attachment> {
    let mut frames: Vec<(String, usize, [f32; 4])> = Vec::new();
    for (page, list) in links.iter_mut().enumerate() {
        list.retain(|l| match l.uri.strip_prefix("n0te-frame:") {
            Some(v) => {
                if !frames.iter().any(|f| f.0 == v) {
                    frames.push((v.to_string(), page, l.rect));
                }
                false
            }
            None => true,
        });
    }
    if !attach {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (video, page, rect) in frames {
        let Some(v) = nb.video(&video) else { continue };
        let Some(f) = v.file.as_ref() else { continue };
        let Ok(data) = lib.blob(&f.blob) else { continue };
        let ext = f.name.rsplit_once('.').map(|(_, e)| e.to_string()).unwrap_or_else(|| "mp4".into());
        let base: String = v.name().chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).take(80).collect();
        let mime = if f.mime.is_empty() { n0te_core::video::player::mime_of(&f.name).to_string() } else { f.mime.clone() };
        out.push(crate::ink_writer::Attachment { name: format!("{base}.{ext}"), mime, data, play_at: playable.then_some((page, rect)) });
    }
    out
}

/// The strip under a web page's picture in an export that holds its address (points).
pub const WEB_CAPTION: f32 = 18.0;

/// A board's page: its size, how much it was scaled to fit, and where the board's (0, 0) went.
struct BoardPage {
    width: f32,
    height: f32,
    scale: f32,
    origin: (f32, f32),
}

/// Moves what is on a board (strokes, coordinate systems as ink, text boxes, pictures) onto a
/// page around all of it and returns the page (`None` if the board is empty).
fn board_page(strokes: &mut [(Vec<InkPoint>, Brush)], texts: &mut [crate::text_layout::PdfText], images: &mut [crate::ink_writer::PdfImage]) -> Option<BoardPage> {
    let mut b = strokes.iter().map(|(p, br)| ink::bounds(p, br)).filter(|r| !r.is_empty()).fold(Rect::EMPTY, |u, r| u.include(r.x0, r.y0).include(r.x1, r.y1));
    for i in images.iter() {
        b = b.include(i.x, i.y).include(i.x + i.w, i.y + i.h);
    }
    for t in texts.iter() {
        // As tall as its lines are laid out (the last baseline plus a descender).
        let bottom = crate::text_layout::layout(t).last().map_or(t.y + t.size * 1.4, |l| l.baseline + l.size * 0.35);
        b = b.include(t.x, t.y).include(t.x + t.w, bottom);
    }
    if b.is_empty() {
        return None;
    }
    let (w, h) = (b.x1 - b.x0 + 2.0 * BOARD_MARGIN, b.y1 - b.y0 + 2.0 * BOARD_MARGIN);
    let k = (MAX_PAGE / w.max(h)).min(1.0);
    let (mx, my) = (|x: f32| (x - b.x0 + BOARD_MARGIN) * k, |y: f32| (y - b.y0 + BOARD_MARGIN) * k);
    for (pts, brush) in strokes.iter_mut() {
        for p in pts.iter_mut() {
            p.x = mx(p.x);
            p.y = my(p.y);
        }
        brush.width *= k;
    }
    for i in images.iter_mut() {
        (i.x, i.y, i.w, i.h) = (mx(i.x), my(i.y), i.w * k, i.h * k);
    }
    for t in texts.iter_mut() {
        (t.x, t.y, t.w, t.size) = (mx(t.x), my(t.y), t.w * k, t.size * k);
    }
    Some(BoardPage { width: w * k, height: h * k, scale: k, origin: (mx(0.0), my(0.0)) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use n0te_core::notebook::Side;

    fn stroke(x: f32, y: f32) -> sheet::Stroke {
        let points = vec![InkPoint { x, y, pressure: 0.5, t_ms: 0 }, InkPoint { x: x + 10.0, y, pressure: 0.5, t_ms: 8 }];
        let brush = Brush { width: 2.0, thinning: 0.0, color: 0xFF000000, kind: 0 };
        sheet::Stroke { id: String::new(), bounds: ink::bounds(&points, &brush), brush, points }
    }

    #[test]
    fn a_board_page_holds_its_pictures_and_text_too() {
        let nb = Notebook::create(1, "x").unwrap();
        let (_, board) = nb.add_sheet(None, 0, &SheetSpec::board()).unwrap();
        // Ink near the origin, a picture far right and below, a text box above-left.
        let content = |_: &str| -> Result<(Vec<sheet::Stroke>, Vec<sheet::TextBox>, Vec<sheet::ImageObj>)> {
            Ok((
                vec![stroke(0.0, 0.0)],
                vec![sheet::TextBox { id: "t".into(), x: -300.0, y: -200.0, w: 200.0, size: 14.0, text: "Hallo\nzwei Zeilen".into(), angle: 0.0 }],
                vec![sheet::ImageObj { id: "i".into(), blob: "b".into(), x: 900.0, y: 700.0, w: 300.0, h: 200.0, angle: 0.0 }],
            ))
        };
        let pages = export_sheets_with_images(&nb, Some(&[board]), ExportOrder::Inline, content, |_| Some(vec![0xFF, 0xD8])).unwrap();
        let SheetSource::Blank { width, height } = pages[0].source else { panic!() };
        // From the text's left edge (-300) to the picture's right edge (1200), its top (-200) to the picture's bottom (900).
        assert!((width - (1500.0 + 2.0 * BOARD_MARGIN)).abs() < 0.01, "{width}");
        assert!((height - (1100.0 + 2.0 * BOARD_MARGIN)).abs() < 0.01, "{height}");
        let (t, i) = (&pages[0].texts[0], &pages[0].images[0]);
        assert_eq!((t.x, t.y), (BOARD_MARGIN, BOARD_MARGIN), "the text box moved with the page");
        assert_eq!((i.x, i.y, i.w, i.h), (1200.0 + BOARD_MARGIN, 900.0 + BOARD_MARGIN, 300.0, 200.0));
        let p = pages[0].strokes[0].0[0];
        assert!((p.x - (300.0 + BOARD_MARGIN)).abs() < 0.01 && (p.y - (200.0 + BOARD_MARGIN)).abs() < 0.01, "{p:?}");
        // Its dots come along (boards had no background in the PDF): where the board's (0, 0)
        // went, as far apart as on screen.
        let paper = pages[0].paper.expect("the board's dots");
        assert_eq!(paper.background, Background::Dots);
        assert!((paper.origin.0 - (300.0 + BOARD_MARGIN)).abs() < 0.01 && (paper.origin.1 - (200.0 + BOARD_MARGIN)).abs() < 0.01, "{:?}", paper.origin);
        let step = if SheetSpec::board().spacing < 4.0 { 24.0 } else { SheetSpec::board().spacing };
        assert!((paper.spacing - step).abs() < 0.01, "{}", paper.spacing);
    }

    #[test]
    fn a_web_page_exports_as_its_picture_with_its_address_under_it() {
        let nb = Notebook::create(1, "x").unwrap();
        let spec = n0te_core::webpage::new_spec("https://example.org/page", "laptop").unwrap();
        let (_, web) = nb.add_sheet(None, 0, &spec).unwrap();
        // What the apps hand in: the picture first (Sheet::images_with_web), then the rest.
        let s = sheet::Sheet::create(1).unwrap();
        s.set_web_snapshot("snap", 960.0, 540.0).unwrap();
        s.add_image("pic", 10.0, 10.0, 50.0, 50.0).unwrap();
        let content = |_: &str| -> Result<(Vec<sheet::Stroke>, Vec<sheet::TextBox>, Vec<sheet::ImageObj>)> { Ok((vec![stroke(5.0, 5.0)], Vec::new(), s.images_with_web())) };
        let pages = export_sheets_with_images(&nb, Some(&[web]), ExportOrder::Inline, content, |_| Some(vec![0xFF, 0xD8])).unwrap();
        let SheetSource::Blank { width, height } = pages[0].source else { panic!("a blank page") };
        assert_eq!((width, height), (960.0, 540.0 + WEB_CAPTION));
        assert_eq!(pages[0].images.len(), 2);
        assert_eq!((pages[0].images[0].x, pages[0].images[0].w, pages[0].images[0].h), (0.0, 960.0, 540.0), "the picture covers the page, under the rest");
        assert!(pages[0].paper.is_none());
        let caption = pages[0].texts.last().expect("the address");
        assert_eq!(caption.text, "https://example.org/page");
        assert!(caption.y >= 540.0 && caption.y + caption.size < 540.0 + WEB_CAPTION);
        assert_eq!(pages[0].strokes.len(), 1);
    }

    #[test]
    fn export_order_selection_and_boards() {
        let nb = Notebook::create(1, "x").unwrap();
        let pdf = SheetSpec { pdf: Some(("b".repeat(64), 3)), ..SheetSpec::a4(Background::Blank) };
        let (main, s_main) = nb.add_sheet(None, 0, &pdf).unwrap();
        let (_, s_right) = nb.add_side_sheet(&main, Side::Right, 0, &SheetSpec::a4(Background::Lines)).unwrap();
        let (_, s_left) = nb.add_side_sheet(&main, Side::Left, 0, &SheetSpec::a4(Background::Grid)).unwrap();
        let g = nb.add_group(None, 1, "G").unwrap();
        let (_, s_board) = nb.add_sheet(Some(&g), 0, &SheetSpec::board()).unwrap();
        let (_, s_empty) = nb.add_sheet(Some(&g), 1, &SheetSpec::board()).unwrap();
        nb.set_collapsed(&g, true).unwrap(); // collapsed groups are exported too

        let ink = |id: &str| -> Result<Vec<sheet::Stroke>> { Ok(if id == s_board { vec![stroke(-500.0, 1000.0), stroke(-400.0, 1200.0)] } else { vec![] }) };
        let all = export_sheets(&nb, None, ink).unwrap();
        assert_eq!(all.len(), 4, "the empty board is left out");
        assert_eq!(all[0].source, SheetSource::Blank { width: 595.0, height: 842.0 }); // left side sheet first
        assert_eq!(all[1].source, SheetSource::Pdf { doc: "b".repeat(64), page: 3 });
        let SheetSource::Blank { width, height } = all[3].source else { panic!() };
        // Board: strokes span x -500..-390, y 1000..1200 (+ brush and margin).
        assert!((width - (110.0 + 4.0 + 2.0 * BOARD_MARGIN)).abs() < 0.01 && (height - (200.0 + 4.0 + 2.0 * BOARD_MARGIN)).abs() < 0.01, "{width}x{height}");
        let p = all[3].strokes[0].0[0];
        assert!((p.x - (BOARD_MARGIN + 2.0)).abs() < 0.01 && (p.y - (BOARD_MARGIN + 2.0)).abs() < 0.01, "{p:?}");

        let some = export_sheets(&nb, Some(&[s_right.clone(), s_left.clone(), s_empty]), ink).unwrap();
        assert_eq!(some.len(), 2);
        assert_eq!(some[0].source, all[0].source);
        assert!(export_sheets(&nb, Some(&["nope".to_string()]), ink).is_err());
        let _ = s_main;
    }

    #[test]
    fn side_pages_at_the_end() {
        let nb = Notebook::create(1, "x").unwrap();
        // Pages 1 (PDF page 0) with a left and two right side pages, 2 (a board), 3 (PDF page 2)
        // with a left one. Every page tells which it is by its size or PDF page.
        let page = |n: u32| SheetSpec { pdf: Some(("b".repeat(64), n)), ..SheetSpec::a4(Background::Blank) };
        let side = |w: f32| SheetSpec { width: w, ..SheetSpec::a4(Background::Lines) };
        let (p1, _) = nb.add_sheet(None, 0, &page(0)).unwrap();
        nb.add_side_sheet(&p1, Side::Right, 0, &side(301.0)).unwrap();
        nb.add_side_sheet(&p1, Side::Right, 1, &side(302.0)).unwrap();
        nb.add_side_sheet(&p1, Side::Left, 0, &side(300.0)).unwrap();
        let (_, board) = nb.add_sheet(None, 1, &SheetSpec::board()).unwrap();
        let (p3, _) = nb.add_sheet(None, 2, &page(2)).unwrap();
        nb.add_side_sheet(&p3, Side::Left, 0, &side(310.0)).unwrap();
        let ink = |id: &str| -> Result<(Vec<sheet::Stroke>, Vec<sheet::TextBox>, Vec<sheet::ImageObj>)> {
            Ok((if id == board { vec![stroke(0.0, 0.0)] } else { vec![] }, vec![], vec![]))
        };
        let which = |pages: &[ExportSheet]| -> Vec<String> {
            pages
                .iter()
                .map(|p| match &p.source {
                    SheetSource::Pdf { page, .. } => format!("p{page}"),
                    SheetSource::Blank { .. } if !p.strokes.is_empty() => "board".into(),
                    SheetSource::Blank { width, .. } => format!("s{width}"),
                })
                .collect()
        };
        let inline = export_sheets_with_images(&nb, None, ExportOrder::Inline, ink, |_| None).unwrap();
        assert_eq!(which(&inline), ["s300", "p0", "s301", "s302", "board", "s310", "p2"]);
        let at_end = export_sheets_with_images(&nb, None, ExportOrder::SidesAtEnd, ink, |_| None).unwrap();
        assert_eq!(which(&at_end), ["p0", "board", "p2", "s300", "s301", "s302", "s310"]);
        // Picked pages keep that order too.
        let some: Vec<String> = nb.sheet_order().into_iter().filter(|id| *id != board).collect();
        let picked = export_sheets_with_images(&nb, Some(&some), ExportOrder::SidesAtEnd, ink, |_| None).unwrap();
        assert_eq!(which(&picked), ["p0", "p2", "s300", "s301", "s302", "s310"]);
        // Dragged into an order of its own ("Seiten teilen"): exactly that, each page once.
        let mut hand = some.clone();
        hand.reverse();
        hand.push(hand[0].clone());
        let listed = export_sheets_with_images(&nb, Some(&hand), ExportOrder::AsListed, ink, |_| None).unwrap();
        assert_eq!(which(&listed), ["p2", "s310", "s302", "s301", "p0", "s300"]);
    }
}
