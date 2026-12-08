//! Every page of the notebooks on screen is read for the search, in the background — not only
//! the pages written on in this session (tablet::tablet_tick reads those as they are written):
//! the handwriting (where the system has a recognizer: Windows, the iPad; lines read before,
//! here or on another device, are skipped by their key) and PDF pages without a text layer
//! (OCR, ocr.rs). Both modes, the pages near the view first, a few pages a second, one
//! worker at a time. What is read goes into the sheet, which syncs: Linux, which reads nothing
//! itself, searches what the other devices read.

use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

use iced::Task;
use n0te_core::ink::Rect;
use n0te_core::notebook::SheetSpec;
use n0te_core::sheet::IndexLine;

use crate::app::{App, Message, Screen};
use crate::tablet::recognize;

/// The reader's state (in [`App::indexer`]).
#[derive(Default)]
pub struct Indexer {
    /// Sheets to look at: (notebook, sheet, spec).
    queue: Vec<(String, String, SheetSpec)>,
    /// Notebooks whose sheets were queued (while they stay on screen).
    queued: HashSet<String>,
    /// Sheets looked at, with their file's time and size then: looked at again once it changed.
    seen: HashMap<(String, String), (Option<SystemTime>, u64)>,
    busy: bool,
}

/// What the worker read on one sheet.
#[derive(Debug, Clone)]
pub struct Read {
    pub notebook: String,
    pub sheet: String,
    pub put: Vec<IndexLine>,
    pub drop: Vec<String>,
    /// What OCR read on its PDF page (Some: store it, also when empty).
    pub ocr: Option<Vec<(String, Rect)>>,
}

/// How many sheets one job looks at (most need nothing and take a millisecond).
const BATCH: usize = 6;

impl App {
    /// Every second: queues the sheets of notebooks that came on screen, and reads the next few
    /// (the ones nearest a pane's view first) on a worker thread.
    pub(crate) fn index_tick(&mut self) -> Task<Message> {
        static INK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        static OCR: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let ink = *INK.get_or_init(recognize::available);
        let ocr = *OCR.get_or_init(crate::ocr::available) && self.pdf.is_some();
        if (!ink && !ocr) || self.indexer.busy {
            return Task::none();
        }
        let Screen::Notebook(s) = &self.screen else {
            self.indexer.queue.clear();
            self.indexer.queued.clear();
            return Task::none();
        };
        let shown = s.notebooks();
        // Notebooks gone from the screen are let go; new ones queued.
        self.indexer.queued.retain(|n| shown.contains(n));
        let queued = self.indexer.queued.clone();
        self.indexer.queue.retain(|(n, _, _)| queued.contains(n));
        for nb in shown.iter().filter(|n| !queued.contains(*n)) {
            let Some(o) = s.panes.iter().find(|o| o.id == *nb) else { continue };
            let mut specs = o.nb.sheet_specs();
            for sheet in o.nb.sheet_order() {
                if let Some(spec) = specs.remove(&sheet) {
                    self.indexer.queue.push((nb.clone(), sheet, spec));
                }
            }
            self.indexer.queued.insert(nb.clone());
        }
        // The nearest to a view first; pages in folded groups last.
        let distance = |nb: &str, sheet: &str| -> usize {
            s.panes
                .iter()
                .filter(|o| o.id == nb)
                .filter_map(|o| {
                    let here = o.pages.index_of_number(o.pages.current_number(&o.camera))?;
                    Some(o.pages.page_of_sheet(sheet)?.abs_diff(here))
                })
                .min()
                .unwrap_or(usize::MAX)
        };
        let mut batch = Vec::new();
        while batch.len() < BATCH && !self.indexer.queue.is_empty() {
            let best = (0..self.indexer.queue.len()).min_by_key(|&i| distance(&self.indexer.queue[i].0, &self.indexer.queue[i].1)).unwrap_or(0);
            let (nb, sheet, spec) = self.indexer.queue.swap_remove(best);
            // A page kept open by n0te Tablet is read there, as it is written.
            if self.tablet.sheets.contains_key(&(nb.clone(), sheet.clone())) {
                continue;
            }
            let stamp = self.lib.sheet_file(&nb, &sheet).ok().and_then(|p| std::fs::metadata(p).ok()).map(|m| (m.modified().ok(), m.len()));
            let Some(stamp) = stamp else { continue };
            if self.indexer.seen.get(&(nb.clone(), sheet.clone())) == Some(&stamp) {
                continue;
            }
            self.indexer.seen.insert((nb.clone(), sheet.clone()), stamp);
            batch.push((nb, sheet, spec));
        }
        if batch.is_empty() {
            return Task::none();
        }
        self.indexer.busy = true;
        let (root, pdf) = (self.lib.root().to_path_buf(), self.pdf.clone());
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let mut out = Vec::new();
            if let Ok(lib) = n0te_core::store::Library::open(&root) {
                for (nb, sheet, spec) in batch {
                    let Ok(s) = lib.load_sheet(&nb, &sheet) else { continue };
                    let (put, drop) = if ink { recognize::prepare(&s).map(recognize::read).unwrap_or_default() } else { Default::default() };
                    let ocr = match (&pdf, &spec.pdf) {
                        (Some(pdf), Some((blob, page))) if ocr && s.pdf_ocr().is_none() && pdf.page_lines(blob, *page).is_empty() => read_page(pdf, blob, *page, &spec),
                        _ => None,
                    };
                    if !put.is_empty() || !drop.is_empty() || ocr.is_some() {
                        out.push(Read { notebook: nb, sheet, put, drop, ocr });
                    }
                }
            }
            let _ = tx.send(out);
        });
        Task::perform(rx, |r| Message::IndexRead(r.unwrap_or_default()))
    }

    /// What the worker read goes into the sheets (the open copy n0te Tablet keeps, else the
    /// stored one), stored without counting as an edit.
    pub(crate) fn on_index_read(&mut self, read: Vec<Read>) {
        self.indexer.busy = false;
        for r in read {
            let keep = |s: &n0te_core::sheet::Sheet| -> n0te_core::Result<()> {
                if !r.put.is_empty() || !r.drop.is_empty() {
                    s.set_index(&r.put, &r.drop)?;
                }
                if let Some(lines) = &r.ocr {
                    s.set_pdf_ocr(lines)?;
                }
                Ok(())
            };
            let Ok(s) = self.lib.load_sheet(&r.notebook, &r.sheet) else { continue };
            if keep(&s).is_ok() && self.lib.save_sheet_quietly(&r.notebook, &r.sheet, &s).is_ok() {
                // Our own save: the notebook isn't read again as if another program saved it.
                self.saved_here(&r.notebook);
                let stamp = self.lib.sheet_file(&r.notebook, &r.sheet).ok().and_then(|p| std::fs::metadata(p).ok()).map(|m| (m.modified().ok(), m.len()));
                if let Some(stamp) = stamp {
                    self.indexer.seen.insert((r.notebook.clone(), r.sheet.clone()), stamp);
                }
            }
        }
    }
}

/// OCR of one PDF page (worker thread): drawn sharp enough, read, in page points. None when it
/// couldn't be drawn (tried again next time).
fn read_page(pdf: &crate::pdf::Pdf, blob: &str, page: u32, spec: &SheetSpec) -> Option<Vec<(String, Rect)>> {
    // The PDF page as printed (upright, also when the page is turned): pdfium draws it so, and
    // OCR boxes are kept in its points.
    let (page_w, page_h) = spec.pdf_size();
    if page_w <= 0.0 || page_h <= 0.0 {
        return None;
    }
    let px = crate::ocr::width_for(page_w, page_h);
    let img = pdf.render_page(blob, page, px)?;
    Some(crate::ocr::to_page(crate::ocr::read(img.width, img.height, &img.data), img.width, page_w))
}
