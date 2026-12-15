//! The library's search in the content: while something is typed into the library's search
//! field (Start, Alle, a folder), every notebook's handwriting, typed text, headings, graphs and
//! PDF text (also what OCR read on scanned pages) is searched in the background, 250 ms after
//! the last key, the notebook changed last first. What it finds shows below the titles that
//! match, notebook › page with a short piece of text; a click opens the notebook at that spot.
//! What each page says is kept (n0te_core::search::LibraryText), so typing on reads only what
//! changed since.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length, Padding, Task};
use n0te_core::search::{HitKind, LibraryText, NotebookFound, PageFound};

use crate::app::{App, Message, Screen};
use crate::i18n::{tr, trf};
use crate::library::fit;
use crate::theme;
use crate::ui::{self, Glyph};

/// The search's state (in [`App::lib_search`]).
#[derive(Default)]
pub struct State {
    /// The query of the results shown (or being searched).
    pub query: String,
    /// What it found so far, by notebook, in the order found.
    pub found: Vec<NotebookFound>,
    /// A search is under way.
    pub busy: bool,
    /// Bumped by every key: only the last key's timer searches.
    typed: u64,
    /// Bumped by every search started (an older one stops at its next notebook).
    latest: Arc<AtomicU64>,
    cache: Arc<Mutex<LibraryText>>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// The pause after the key with this number is over.
    Due(u64),
    /// A notebook with hits (search number).
    Found(u64, NotebookFound),
    Done(u64),
    /// A hit: its notebook opens there (notebook, sheet, spot in sheet points).
    Open(String, String, [f32; 4]),
}

fn lm(m: Msg) -> Message {
    Message::LibSearch(m)
}

/// How many pages of one notebook show (the rest are counted).
const PAGES_SHOWN: usize = 4;

pub fn hit_id(notebook: &str, sheet: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-content-hit-{notebook}-{sheet}"))
}

/// A page's name in the results: its title or first heading, else "Seite 3" (with its side).
pub fn page_label(p: &PageFound) -> String {
    let base = match p.side {
        0 => trf("Seite {}", &[&p.number]),
        s if s < 0 => trf("Seite {} · links", &[&p.number]),
        _ => trf("Seite {} · rechts", &[&p.number]),
    };
    let own = if !p.title.trim().is_empty() { p.title.trim() } else { p.heading.trim() };
    if own.is_empty() || p.side != 0 { base } else { format!("{base} · {}", fit(own, 30)) }
}

fn glyph_of(k: HitKind) -> Glyph {
    match k {
        HitKind::Ink => Glyph::Pen,
        HitKind::Text => Glyph::Text,
        HitKind::Heading => Glyph::Heading,
        HitKind::Pdf => Glyph::Pdf,
        HitKind::Plot => Glyph::Plot,
        HitKind::Web => Glyph::Link,
    }
}

/// The results below the titles: a heading, then each notebook with its pages (none while the
/// query isn't searched yet).
pub fn section(app: &App) -> Vec<Element<'_, Message>> {
    let s = &app.lib_search;
    let query = app.shelf.query.trim();
    if query.is_empty() || (s.found.is_empty() && !s.busy) || s.query.trim() != query {
        return if s.busy || s.query.trim() != query { vec![text(tr("Suche im Inhalt …")).size(13).color(theme::p().muted).into()] } else { Vec::new() };
    }
    let pages: usize = s.found.iter().map(|f| f.pages.len()).sum();
    let head = if s.busy { tr("Im Inhalt · sucht weiter …").to_string() } else if pages == 1 { tr("Im Inhalt · 1 Seite").to_string() } else { trf("Im Inhalt · {} Seiten", &[&pages]) };
    let mut out: Vec<Element<'_, Message>> = vec![container(theme::caption(&head)).padding(Padding { top: 10.0, ..Padding::ZERO }).into()];
    for f in &s.found {
        let mut col = column![row![
            ui::glyph(Glyph::Page, theme::p().muted, 16.0),
            text(fit(&f.title, 60)).size(15).font(theme::title_font()).color(theme::p().text),
            text(if f.folder.is_empty() { String::new() } else { f.folder.replace('/', " › ") }).size(12).color(theme::p().muted),
        ]
        .spacing(10)
        .align_y(Alignment::Center)]
        .spacing(4);
        for p in f.pages.iter().take(PAGES_SHOWN) {
            let r = row![
                ui::glyph(glyph_of(p.kind), theme::p().muted, 15.0),
                text(page_label(p)).size(13).font(theme::SANS_MEDIUM).color(theme::p().text).width(Length::Fixed(190.0)).wrapping(text::Wrapping::None),
                text(p.snippet.clone()).size(13).color(theme::p().muted).width(Length::Fill).wrapping(text::Wrapping::None),
            ]
            .spacing(10)
            .align_y(Alignment::Center);
            col = col.push(container(button(r).padding([7, 12]).width(Length::Fill).on_press(lm(Msg::Open(f.notebook.clone(), p.sheet_id.clone(), p.rect))).style(ui::item_style(false))).id(hit_id(&f.notebook, &p.sheet_id)));
        }
        if f.pages.len() > PAGES_SHOWN {
            col = col.push(container(text(trf("und {} weitere Seiten", &[&(f.pages.len() - PAGES_SHOWN)])).size(12).color(theme::p().muted)).padding(Padding { left: 37.0, ..Padding::ZERO }));
        }
        out.push(container(col).padding([12, 14]).width(Length::Fill).max_width(980).style(theme::group).into());
    }
    out.push(Space::new().height(4).into());
    out
}

impl App {
    /// The library's query changed: the content is searched after a pause (an old search ends).
    pub(crate) fn content_typed(&mut self) -> Task<Message> {
        let s = &mut self.lib_search;
        s.typed += 1;
        s.latest.fetch_add(1, Ordering::Relaxed);
        if self.shelf.query.trim().is_empty() {
            s.found.clear();
            s.query.clear();
            s.busy = false;
            return Task::none();
        }
        let n = s.typed;
        Task::perform(crate::search::after(crate::search::DEBOUNCE), move |_| lm(Msg::Due(n)))
    }

    pub(crate) fn on_lib_search(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Due(n) => {
                if n != self.lib_search.typed || !matches!(self.screen, Screen::Library) {
                    return Task::none();
                }
                return self.content_search();
            }
            Msg::Found(generation, f) => {
                let s = &mut self.lib_search;
                if generation == s.latest.load(Ordering::Relaxed) {
                    s.found.push(f);
                }
            }
            Msg::Done(generation) => {
                if generation == self.lib_search.latest.load(Ordering::Relaxed) {
                    self.lib_search.busy = false;
                }
            }
            Msg::Open(nb, sheet, r) => {
                let task = self.handle(Message::Open(nb));
                if let Some(o) = self.pane_mut() {
                    if o.camera.viewport.width <= 0.0 {
                        o.start = Some(sheet);
                        return task;
                    }
                }
                let shown = self.handle(Message::Reveal(sheet, r));
                return Task::batch([task, shown]);
            }
        }
        Task::none()
    }

    /// Searches every notebook for the query on a thread of its own; each notebook with hits
    /// comes back as it is found.
    fn content_search(&mut self) -> Task<Message> {
        let s = &mut self.lib_search;
        let generation = s.latest.fetch_add(1, Ordering::Relaxed) + 1;
        s.query = self.shelf.query.trim().to_string();
        s.found.clear();
        s.busy = true;
        // What is typed or written right now counts too.
        self.save_all();
        crate::saver::flush();
        let s = &self.lib_search;
        let (query, latest, cache, root, pdf) = (s.query.clone(), s.latest.clone(), s.cache.clone(), self.lib.root().to_path_buf(), self.pdf.clone());
        let (tx, rx) = iced::futures::channel::mpsc::unbounded();
        std::thread::spawn(move || {
            let Ok(lib) = n0te_core::store::Library::open(&root) else { return };
            let mut cache = cache.lock().unwrap_or_else(|p| p.into_inner());
            let mut lines = |blob: &str, page: u32| pdf.as_ref().map(|p| p.page_lines(blob, page)).unwrap_or_default();
            for id in n0te_core::search::notebooks_by_recent(&lib) {
                if latest.load(Ordering::Relaxed) != generation {
                    return;
                }
                if let Some(f) = cache.search_notebook(&lib, &id, &query, &mut lines)
                    && tx.unbounded_send(Msg::Found(generation, f)).is_err()
                {
                    return;
                }
            }
            let _ = tx.unbounded_send(Msg::Done(generation));
        });
        Task::run(rx, lm)
    }
}
