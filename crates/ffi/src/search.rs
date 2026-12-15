//! The library's search for the tablet app (n0te_core::search::LibraryText): every notebook's
//! handwriting, typed text, headings and PDF text (also what OCR read on scanned pages), one
//! notebook at a time so the app shows results as they come and can stop when the query
//! changes. And OCR's part: which PDF pages want reading, storing what ML Kit read.

use std::sync::{Arc, Mutex};

use crate::pdf::PdfService;
use crate::{FfiHitKind, N0teError, NoteLibrary, NotebookHandle, lock};
use n0te_core::ink::Rect;
use n0te_core::search::{HitKind, LibraryText};

type R<T> = Result<T, N0teError>;

fn kind(k: HitKind) -> FfiHitKind {
    match k {
        HitKind::Ink => FfiHitKind::Ink,
        HitKind::Text => FfiHitKind::Text,
        HitKind::Heading => FfiHitKind::Heading,
        HitKind::Pdf => FfiHitKind::Pdf,
        HitKind::Plot => FfiHitKind::Plot,
        HitKind::Web => FfiHitKind::Web,
    }
}

/// A page with something found: its sheet, page number (side pages carry their main page's) and
/// side (0 main, -1 … left, 1 … right), its title and first heading, the best hit (kind, a
/// short piece of text around it, where on the page).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPageFound {
    pub sheet_id: String,
    pub number: u32,
    pub side: i32,
    pub title: String,
    pub heading: String,
    pub kind: FfiHitKind,
    pub snippet: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// What the search found in one notebook: its pages in outline order.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiNotebookFound {
    pub notebook: String,
    pub title: String,
    pub folder: String,
    pub pages: Vec<FfiPageFound>,
}

/// The library's search: keeps what each page says, so the next query reads only what changed.
#[derive(uniffi::Object)]
pub struct LibrarySearch {
    lib: Arc<NoteLibrary>,
    text: Mutex<LibraryText>,
}

#[uniffi::export]
impl LibrarySearch {
    #[uniffi::constructor]
    pub fn new(lib: Arc<NoteLibrary>) -> Arc<Self> {
        Arc::new(LibrarySearch { lib, text: Mutex::new(LibraryText::default()) })
    }

    /// Every notebook, the one changed last first (search them in this order).
    pub fn notebooks(&self) -> Vec<String> {
        n0te_core::search::notebooks_by_recent(&self.lib.inner)
    }

    /// Searches notebook `id` for `query` (with `pdf`: also its PDF pages' text); None when
    /// nothing is found.
    pub fn search_notebook(&self, id: String, query: String, pdf: Option<Arc<PdfService>>) -> Option<FfiNotebookFound> {
        let mut lines = |blob: &str, page: u32| pdf.as_ref().map(|p| p.page_lines(blob, page)).unwrap_or_default();
        let found = lock(&self.text).search_notebook(&self.lib.inner, &id, &query, &mut lines)?;
        Some(FfiNotebookFound {
            notebook: found.notebook,
            title: found.title,
            folder: found.folder,
            pages: found
                .pages
                .into_iter()
                .map(|p| FfiPageFound { sheet_id: p.sheet_id, number: p.number, side: p.side, title: p.title, heading: p.heading, kind: kind(p.kind), snippet: p.snippet, x0: p.rect[0], y0: p.rect[1], x1: p.rect[2], y1: p.rect[3] })
                .collect(),
        })
    }
}

/// A PDF page OCR should read: its sheet, the PDF (blob) and page, its size as printed (pt,
/// upright: also when the page is turned).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiOcrPage {
    pub sheet_id: String,
    pub blob: String,
    pub page: u32,
    pub width: f32,
    pub height: f32,
}

/// A line OCR read: its text and box (PDF page points, as printed).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiOcrLine {
    pub text: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

#[uniffi::export]
impl NotebookHandle {
    /// The notebook's PDF pages without a text layer (scanned slides) that OCR hasn't read yet
    /// (here or on another device), in page order.
    pub fn ocr_wanted(&self, pdf: Arc<PdfService>) -> Vec<FfiOcrPage> {
        let id = self.id();
        let specs: Vec<(String, n0te_core::notebook::SheetSpec)> = {
            let nb = lock(&self.nb);
            let mut all = nb.sheet_specs();
            nb.sheet_order().into_iter().filter_map(|s| all.remove(&s).map(|spec| (s, spec))).collect()
        };
        let mut out = Vec::new();
        for (sheet, spec) in specs {
            let Some((blob, page)) = spec.pdf.clone() else { continue };
            if !pdf.page_lines(&blob, page).is_empty() {
                continue;
            }
            let read = match self.open_sheet_handle(&sheet) {
                Some(h) => lock(&h.sheet).pdf_ocr().is_some(),
                None => self.lib.inner.load_sheet(&id, &sheet).map(|s| s.pdf_ocr().is_some()).unwrap_or(true),
            };
            if !read {
                // The PDF page as printed (upright): pdfium draws it so, OCR boxes are kept so.
                let (width, height) = spec.pdf_size();
                out.push(FfiOcrPage { sheet_id: sheet, blob, page, width, height });
            }
        }
        out
    }

    /// Stores what OCR read on sheet `sheet_id`'s PDF page (none: it holds no text); it syncs,
    /// undo leaves it alone, the page keeps its place under "Zuletzt bearbeitet".
    pub fn set_ocr(&self, sheet_id: String, lines: Vec<FfiOcrLine>) -> R<()> {
        let lines: Vec<(String, Rect)> = lines.into_iter().map(|l| (l.text, Rect::new(l.x0, l.y0, l.x1, l.y1))).collect();
        let id = self.id();
        match self.open_sheet_handle(&sheet_id) {
            Some(h) => {
                let s = lock(&h.sheet);
                s.set_pdf_ocr(&lines)?;
                self.lib.inner.save_sheet_quietly(&id, &sheet_id, &s)?;
            }
            None => {
                let s = self.lib.inner.load_sheet(&id, &sheet_id)?;
                s.set_pdf_ocr(&lines)?;
                self.lib.inner.save_sheet_quietly(&id, &sheet_id, &s)?;
            }
        }
        Ok(())
    }
}
