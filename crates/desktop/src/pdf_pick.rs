//! PDFs in, like pictures: "PDF einfügen" in a notebook offers "Datei wählen …" and the PDFs
//! taken in lately and the newest ones in Downloads / Documents, each with its first page as a
//! small picture, its folder, pages and age (core `import::recent_files`); and where the pages
//! go — at the start, after a page (picked in a strip of the notebook's pages) or at the end
//! (core `import::Place`). The import dialog's "An Notizbuch anhängen" asks the same.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::widget::image::Handle;
use iced::{Alignment, Element, Length, Padding, Task};
use n0te_core::import::{self, Place};
use n0te_core::notebook::{Notebook, OutlineRow};

use crate::app::{App, Message, Screen};
use crate::i18n::{tr, trf};
use crate::library::fit;
use crate::theme::{self, p};
use crate::ui::{self, Glyph, Kind};

/// The dialog's state (in [`App::pdf_pick`]).
#[derive(Debug, Default)]
pub struct State {
    /// Where the pages go in the open notebook ("PDF einfügen").
    pub place: Place,
    /// First pages as small pictures and how many pages each PDF has (made in the background).
    pub thumbs: HashMap<PathBuf, (Handle, u32)>,
    /// Asked for already (made, or failed: not asked again).
    asked: HashSet<PathBuf>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Where the pages go ("PDF einfügen").
    Place(Place),
    /// "Datei wählen …": the system's file dialog; what was picked.
    Pick,
    Picked(Vec<PathBuf>),
    /// Small pictures made in the background: (path, RGBA, width, height, pages).
    Thumbs(Vec<(PathBuf, Vec<u8>, u32, u32, u32)>),
}

fn pm(m: Msg) -> Message {
    Message::PdfPick(m)
}

/// How many PDFs the list shows.
pub const SHOWN: usize = 14;
/// Bigger files get no picture (reading them would take a while).
const THUMB_MAX_BYTES: u64 = 60 * 1024 * 1024;

/// A PDF of the list: where, when (changed or taken in), taken in before.
#[derive(Debug, Clone, PartialEq)]
pub struct Recent {
    pub path: PathBuf,
    pub at: SystemTime,
    pub used: bool,
}

fn ms(t: SystemTime) -> u64 {
    t.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// The PDFs to offer: the ones taken in lately (still there), then the newest found.
pub fn recent(app: &App) -> Vec<Recent> {
    let found: Vec<(String, u64)> = app.pdfs.iter().map(|(p, t)| (p.to_string_lossy().into_owned(), ms(*t))).collect();
    import::recent_files(&app.settings.pdf_used, &found, |p| Path::new(p).is_file(), SHOWN)
        .into_iter()
        .map(|r| Recent { path: PathBuf::from(r.path), at: SystemTime::UNIX_EPOCH + Duration::from_millis(r.at), used: r.used })
        .collect()
}

// --- where the pages go -------------------------------------------------------------------------

/// A main page of the notebook the pages go into: its node, number and title.
#[derive(Debug, Clone, PartialEq)]
pub struct PageRef {
    pub node: String,
    pub number: usize,
    pub title: String,
}

/// The main pages of a notebook (all groups open), numbered.
pub fn page_refs(nb: &Notebook) -> Vec<PageRef> {
    let mut out = Vec::new();
    for r in nb.outline(true) {
        if let OutlineRow::Sheet { node, title, .. } = r {
            out.push(PageRef { node, number: out.len() + 1, title });
        }
    }
    out
}

/// The default place in a notebook: after the page in view when it is open (`here`), else at
/// its end.
pub fn default_place(here: Option<&str>) -> Place {
    here.map(|n| Place::After(n.to_string())).unwrap_or(Place::End)
}

/// The place chip's word: "Am Anfang", "Nach Seite 3", "Am Ende".
fn after_label(place: &Place, pages: &[PageRef]) -> String {
    match place {
        Place::After(n) => pages.iter().find(|p| p.node == *n).map(|p| trf("Nach Seite {}", &[&p.number])).unwrap_or_else(|| tr("Nach einer Seite …").to_string()),
        _ => tr("Nach einer Seite …").to_string(),
    }
}

/// One of the place choices ("start", "after", "end", or `page-<node>` in the strip).
pub fn place_id(what: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-pdf-place-{what}"))
}

/// Where the pages go: "Am Anfang", "Nach Seite N", "Am Ende", and the notebook's pages in a
/// strip (a click: after that one; `open`: the notebook on screen, its pages as pictures).
pub fn places<'a>(place: &Place, pages: &[PageRef], open: Option<&'a crate::app::Open>, on: impl Fn(Place) -> Message + 'a) -> Element<'a, Message> {
    let after_node = match place {
        Place::After(n) => Some(n.clone()),
        _ => None,
    };
    let first_after = after_node.clone().or_else(|| pages.last().map(|p| p.node.clone()));
    let chips = row![
        container(ui::small_choice(tr("Am Anfang"), *place == Place::Start).on_press(on(Place::Start))).id(place_id("start")),
        container(ui::small_choice(&after_label(place, pages), after_node.is_some()).on_press_maybe(first_after.map(|n| on(Place::After(n))))).id(place_id("after")),
        container(ui::small_choice(tr("Am Ende"), *place == Place::End).on_press(on(Place::End))).id(place_id("end")),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let mut strip = row![].spacing(8).align_y(Alignment::End);
    for pr in pages.iter().take(200) {
        let on_it = after_node.as_deref() == Some(pr.node.as_str());
        let picture: Element<'a, Message> = match open.and_then(|o| o.pages.pages.iter().position(|x| x.placed.node == pr.node).map(|i| (o, i))) {
            Some((o, i)) => crate::pages::thumb(&o.pages, i, 46.0, on_it).into(),
            None => container(text(pr.number.to_string()).size(13).font(theme::SANS_BOLD).color(if on_it { p().accent } else { p().muted }))
                .center_x(46)
                .center_y(60)
                .style(move |_| container::Style { background: Some(iced::Color::WHITE.into()), border: iced::Border { color: if on_it { p().accent } else { p().border }, width: if on_it { 2.0 } else { 1.0 }, radius: 4.0.into() }, ..Default::default() })
                .into(),
        };
        let label = text(trf("nach {}", &[&pr.number])).size(10).color(if on_it { p().accent } else { p().muted }).wrapping(text::Wrapping::None);
        strip = strip.push(container(button(column![picture, label].spacing(3).align_x(Alignment::Center)).padding(2).on_press(on(Place::After(pr.node.clone()))).style(ui::item_style(on_it))).id(place_id(&format!("page-{}", pr.node))));
    }
    let strip = scrollable(container(strip).padding(Padding { bottom: 6.0, ..Padding::ZERO })).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(3).scroller_width(3))).style(crate::library::scroll_quiet);
    column![theme::caption(tr("Wohin im Notizbuch")), chips, strip].spacing(8).into()
}

// --- the list of PDFs ------------------------------------------------------------------------

/// The `i`-th PDF of the list.
pub fn recent_id(i: usize) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-pdf-recent-{i}"))
}

/// "Datei wählen …".
pub fn pick_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-pdf-pick")
}

/// A PDF as a row: its first page, its name, folder, pages and age ("eben eingefügt" for one
/// taken in before); a click sends `msg`.
pub fn pdf_row<'a>(app: &'a App, r: &Recent, i: usize, msg: Message) -> Element<'a, Message> {
    let name = r.path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = r.path.parent().and_then(|d| d.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let (picture, pages): (Element<'a, Message>, Option<u32>) = match app.pdf_pick.thumbs.get(&r.path) {
        Some((h, n)) => (iced::widget::image(h.clone()).width(40).height(52).content_fit(iced::ContentFit::Cover).into(), Some(*n)),
        None => (container(ui::glyph(Glyph::Pdf, p().muted, 20.0)).center_x(40).center_y(52).into(), None),
    };
    let picture = container(picture).style(|_| container::Style { border: iced::Border { color: p().border, width: 1.0, radius: 4.0.into() }, ..Default::default() });
    let mut meta: Vec<String> = vec![dir];
    if let Some(n) = pages {
        meta.push(if n == 1 { tr("1 Seite").to_string() } else { trf("{} Seiten", &[&n]) });
    }
    meta.push(if r.used { trf("eingefügt {}", &[&crate::library::age(r.at)]) } else { crate::library::age(r.at) });
    let words = column![text(fit(&name, 54)).size(14).color(p().text).wrapping(text::Wrapping::None), text(meta.join(" · ")).size(11.5).font(theme::meta_font()).color(p().muted).wrapping(text::Wrapping::None)].spacing(2);
    container(button(row![picture, words].spacing(14).align_y(Alignment::Center)).padding([6, 10]).width(Length::Fill).on_press(msg).style(ui::item_style(false))).id(recent_id(i)).into()
}

/// "PDF einfügen" in a notebook: where the pages go, "Datei wählen …", the PDFs to offer.
pub fn dialog<'a>(app: &'a App) -> Element<'a, Message> {
    let head = row![theme::heading(tr("PDF einfügen"), 22.0), Space::new().width(Length::Fill), ui::btn(tr("Schließen"), Kind::Quiet).on_press(Message::ShowPdfImport(false))].align_y(Alignment::Center);
    let mut col = column![head].spacing(12);
    if let Screen::Notebook(s) = &app.screen {
        let o = s.active_pane();
        col = col.push(places(&app.pdf_pick.place, &page_refs(&o.nb), Some(o), |pl| pm(Msg::Place(pl))));
    }
    col = col.push(row![container(ui::btn(tr("Datei wählen …"), Kind::Primary).on_press(pm(Msg::Pick))).id(pick_id()), Space::new().width(12), text("PDF").size(12).color(p().muted)].align_y(Alignment::Center));
    col = col.push(theme::caption(tr("Zuletzt")));
    let list = recent(app);
    if list.is_empty() {
        col = col.push(text(tr("Keine PDFs in Downloads oder Dokumente.")).size(13).color(p().muted));
    }
    let mut rows = column![].spacing(2);
    for (i, r) in list.iter().enumerate() {
        rows = rows.push(pdf_row(app, r, i, Message::ImportPdf(r.path.clone())));
    }
    col = col.push(scrollable(rows).style(theme::scroll_dark).height(Length::Shrink));
    col = col.push(text(tr("Oder eine PDF- bzw. .n0te-Datei ins Fenster ziehen.")).size(12).color(p().muted));
    container(col).padding(24).width(640).max_height(720).style(theme::panel).into()
}

// --- what it does ------------------------------------------------------------------------------

impl App {
    pub(crate) fn on_pdf_pick(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Place(pl) => self.pdf_pick.place = pl,
            Msg::Pick => return Task::perform(crate::dialogs::off_thread(|| crate::dialogs::pick_files(tr("PDF einfügen"), &[("PDF", &["pdf"][..])], false)), |files| pm(Msg::Picked(files))),
            Msg::Picked(files) => {
                if let Some(f) = files.into_iter().next() {
                    return self.handle(Message::ImportPdf(f));
                }
            }
            Msg::Thumbs(list) => {
                for (path, rgba, w, h, n) in list {
                    self.pdf_pick.thumbs.insert(path, (Handle::from_rgba(w, h, rgba), n));
                }
            }
        }
        Task::none()
    }

    /// "PDF einfügen" opens: the pages go after the page in view; the PDFs' pictures are made.
    pub(crate) fn pdf_pick_opened(&mut self) -> Task<Message> {
        if let Screen::Notebook(s) = &self.screen {
            let o = s.active_pane();
            let here = o.pages.index_of_number(o.pages.current_number(&o.camera)).map(|i| o.pages.pages[i].placed.node.clone());
            self.pdf_pick.place = default_place(here.as_deref());
        }
        self.pdf_thumbs()
    }

    /// The first pages of the PDFs on offer, made in the background (each once).
    pub(crate) fn pdf_thumbs(&mut self) -> Task<Message> {
        let Some(pdf) = self.pdf.clone() else { return Task::none() };
        let todo: Vec<PathBuf> = recent(self).into_iter().map(|r| r.path).filter(|p| !self.pdf_pick.asked.contains(p)).collect();
        if todo.is_empty() {
            return Task::none();
        }
        self.pdf_pick.asked.extend(todo.iter().cloned());
        Task::perform(
            crate::dialogs::off_thread(move || {
                todo.into_iter()
                    .filter_map(|path| {
                        if std::fs::metadata(&path).ok()?.len() > THUMB_MAX_BYTES {
                            return None;
                        }
                        let bytes = std::fs::read(&path).ok()?;
                        let (rgba, n) = pdf.worker.call(n0te_pdf::worker::priority::BACKGROUND, move |d| -> Option<(n0te_pdf::Rgba, u32)> {
                            let doc = d.engine().open(bytes).ok()?;
                            let n = doc.page_count();
                            Some((doc.render_page(0, 120).ok()?, n))
                        }).ok()??;
                        Some((path, rgba.data, rgba.width, rgba.height, n))
                    })
                    .collect::<Vec<_>>()
            }),
            |t| pm(Msg::Thumbs(t)),
        )
    }

    /// PDF `path` was taken in now: it leads the list next time.
    pub(crate) fn pdf_used(&mut self, path: &Path) {
        let now = ms(SystemTime::now());
        self.settings.pdf_used = import::note_used(&self.settings.pdf_used, &path.to_string_lossy(), now, crate::settings::PDF_USED_KEPT);
        if self.persist_settings {
            self.settings.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use n0te_core::notebook::{Background, SheetSpec};

    #[test]
    fn pages_are_numbered_through_their_groups_and_the_place_starts_after_the_page_in_view() {
        let nb = Notebook::create(1, "p").unwrap();
        let (a, _) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Blank)).unwrap();
        let g = nb.add_group(None, 1, "G").unwrap();
        let (b, _) = nb.add_sheet(Some(&g), 0, &SheetSpec::a4(Background::Blank)).unwrap();
        let refs = page_refs(&nb);
        assert_eq!(refs.iter().map(|r| (r.node.as_str(), r.number)).collect::<Vec<_>>(), vec![(a.as_str(), 1), (b.as_str(), 2)]);
        assert_eq!(default_place(Some(&b)), Place::After(b.clone()));
        assert_eq!(default_place(None), Place::End);
        assert_eq!(after_label(&Place::After(b), &refs), "Nach Seite 2");
        assert_eq!(after_label(&Place::End, &refs), "Nach einer Seite …");
    }
}
