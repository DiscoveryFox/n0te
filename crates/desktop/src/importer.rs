//! "Wohin?": a PDF dropped onto the window (or taken from the library's import list) no longer
//! lands at the top level on its own. A small dialog asks where it goes: a new notebook (its
//! title from the file name) in a folder — preselected: the folder open in the library, or the
//! open notebook's — with a subfolder made right there, or appended to a notebook (the open one
//! after the page in view, or any other at its end, found by a search). Several files dropped
//! at once are one dialog with a list. A dropped `.n0te` notebook gets the same folder choice
//! (when it is new here; one already here keeps its folder).

use std::path::{Path, PathBuf};

use iced::widget::{Space, button, column, container, responsive, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::app::{App, Message, Screen};
use crate::i18n::{tr, trf};
use crate::library::{self, Site, fit};
use crate::shelf::{self, Pick};
use crate::theme;
use crate::ui::{self, Glyph, Kind};
use crate::widgets;

/// A file waiting in the dialog: where it is, what it becomes, the title typed for it.
#[derive(Debug, Clone, PartialEq)]
pub struct File {
    pub path: PathBuf,
    pub kind: FileKind,
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Pdf,
    /// A `.n0te` notebook (exported, sent from the tablet).
    Bundle,
}

/// Where the files go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum To {
    /// Each file a new notebook, in [`Incoming::folder`].
    New,
    /// Appended to this notebook (PDFs only).
    Append(String),
}

/// The dialog's state (in [`App::incoming`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Incoming {
    pub files: Vec<File>,
    pub to: To,
    /// The folder new notebooks go into ("" = none).
    pub folder: String,
    /// "Neuer Unterordner" being named (inside [`Incoming::folder`]).
    pub new_folder: Option<String>,
    /// The search over the folders.
    pub folder_query: String,
    /// The search over the notebooks to append to.
    pub query: String,
    /// The notebook open when the files came and the main page in view (its node): appended
    /// to it, the pages go right after that page.
    pub here: Option<(String, Option<String>)>,
    /// Appending: where the pages go in that notebook (after the page in view of the open one,
    /// else at its end), and its pages (for the strip to pick from).
    pub place: n0te_core::import::Place,
    pub pages: Vec<crate::pdf_pick::PageRef>,
}

impl Incoming {
    pub fn pdfs_only(&self) -> bool {
        self.files.iter().all(|f| f.kind == FileKind::Pdf)
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// A file came in (dropped, taken from the import list): the dialog opens or lists it too.
    Add(PathBuf),
    Title(usize, String),
    Remove(usize),
    /// "Neues Notizbuch" / a folder for it ("" = none).
    New,
    Folder(String),
    /// "Neuer Unterordner": the field open / closed, its text, made.
    NewFolder(bool),
    NewFolderName(String),
    /// The search over the folders.
    FolderQuery(String),
    MakeFolder,
    /// "An Notizbuch anhängen": that notebook; the search over them.
    Append(String),
    /// Where in it the pages go.
    Place(n0te_core::import::Place),
    Query(String),
    Confirm,
    Cancel,
}

fn im(m: Msg) -> Message {
    Message::Incoming(m)
}

/// The title a file suggests: its name without the ending, "_" as spaces.
pub fn title_of(path: &Path) -> String {
    let t = path.file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_default();
    let t = t.trim();
    if t.is_empty() { "PDF".into() } else { t.to_string() }
}

pub fn kind_of(path: &Path) -> Option<FileKind> {
    match path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("pdf") => Some(FileKind::Pdf),
        Some("n0te") => Some(FileKind::Bundle),
        _ => None,
    }
}

/// The notebooks to append to, best first: the open one, then by the search (title, folder,
/// tags; as the library's search), the newest first. At most `max`.
pub fn candidates<'a>(app: &'a App, inc: &Incoming, max: usize) -> Vec<&'a crate::app::Entry> {
    let mut list: Vec<&crate::app::Entry> = app.entries.iter().filter(|e| inc.query.trim().is_empty() || shelf::matches(e, &inc.query)).collect();
    list.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    if let Some((here, _)) = &inc.here
        && let Some(i) = list.iter().position(|e| e.id == *here)
    {
        let e = list.remove(i);
        list.insert(0, e);
    }
    // The one picked stays in the list while the search narrows it.
    if let To::Append(id) = &inc.to
        && !list.iter().any(|e| e.id == *id)
        && let Some(e) = app.entries.iter().find(|e| e.id == *id)
    {
        list.insert(0, e);
    }
    list.truncate(max);
    list
}

/// Whether the `.n0te` file at `path` holds a notebook not in the library yet (one that is
/// already here is merged without asking: its folder stays).
pub fn bundle_is_new(lib: &n0te_core::store::Library, path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false };
    match lib.bundle_id(&bytes) {
        Ok(id) => !lib.notebook_ids().unwrap_or_default().contains(&id),
        Err(_) => false,
    }
}

// --- the dialog --------------------------------------------------------------------------------

pub fn title_id(i: usize) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-incoming-title-{i}"))
}

/// A folder's row in the dialog ("" none, "+" the new one).
pub fn folder_tile_id(path: &str) -> iced::widget::Id {
    library::folder_row_id("import", path)
}

pub fn notebook_id(id: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-incoming-nb-{id}"))
}

pub fn new_folder_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-incoming-new-folder")
}

pub fn search_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-incoming-search")
}

/// The dialog (WhereTo): heading, the files with their titles, the two ways as tiles, then
/// the folders or the notebooks, and the buttons. The middle scrolls in a low window.
pub fn view<'a>(app: &'a App, inc: &'a Incoming) -> Element<'a, Message> {
    let dialog = responsive(move |room| {
        let width = 680.0f32.min(room.width - 32.0).max(340.0);
        let n = inc.files.len();
        let heading = if n == 1 { trf("Wohin mit „{}“?", &[&fit(&inc.files[0].title, 40)]) } else { trf("{} Dateien: wohin?", &[&n]) };
        let mut middle = column![].spacing(14);
        // The files and their titles (an appended PDF keeps no title of its own).
        let new = inc.to == To::New;
        for (i, f) in inc.files.iter().enumerate() {
            let g = if f.kind == FileKind::Pdf { Glyph::Pdf } else { Glyph::Page };
            let mut r = row![ui::glyph(g, theme::p().muted, 20.0)].spacing(10).align_y(Alignment::Center);
            if new && f.kind == FileKind::Pdf {
                r = r.push(container(widgets::on_escape(ui::field(tr("Titel"), &f.title).id(title_id(i)).on_input(move |t| im(Msg::Title(i, t))).on_submit(im(Msg::Confirm)), im(Msg::Cancel))).width(Length::Fill));
            } else {
                let name = f.path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                r = r.push(text(fit(&name, 60)).size(14).color(theme::p().text).width(Length::Fill));
            }
            if n > 1 {
                r = r.push(button(ui::glyph(Glyph::Close, theme::p().muted, 14.0)).padding(6).on_press(im(Msg::Remove(i))).style(ui::item_style(false)));
            }
            middle = middle.push(r);
        }
        if inc.pdfs_only() {
            let append_sub = tr("Am Anfang, nach einer Seite oder am Ende").to_string();
            let tiles = row![
                ui::scope_tile(tr("Neues Notizbuch"), &if n == 1 { tr("Eine Seite pro PDF-Seite").to_string() } else { tr("Jede Datei ein Notizbuch").to_string() }, new, im(Msg::New)),
                ui::scope_tile(tr("An Notizbuch anhängen"), &append_sub, !new, im(Msg::Append(match (&inc.to, &inc.here) {
                    (To::Append(id), _) => id.clone(),
                    (_, Some((here, _))) => here.clone(),
                    _ => app.entries.iter().max_by_key(|e| e.modified).map(|e| e.id.clone()).unwrap_or_default(),
                }))),
            ]
            .spacing(10)
            .height(76);
            middle = middle.push(tiles);
        }
        middle = middle.push(if new { folders(app, inc) } else { notebooks(app, inc) });
        // Appending: where the pages go (a strip of the notebook's pages; pictures for the open one).
        if let (To::Append(id), true) = (&inc.to, inc.pdfs_only()) {
            let open = match &app.screen {
                Screen::Notebook(s) => s.panes.iter().find(|o| o.id == *id),
                Screen::Library => None,
            };
            middle = middle.push(crate::pdf_pick::places(&inc.place, &inc.pages, open, |pl| im(Msg::Place(pl))));
        }
        let go = match &inc.to {
            To::New => ui::btn(if n == 1 { tr("Anlegen") } else { tr("Alle anlegen") }, Kind::Primary).on_press_maybe((n > 0).then(|| im(Msg::Confirm))),
            To::Append(id) => ui::btn(tr("Anhängen"), Kind::Primary).on_press_maybe((!id.is_empty() && app.entries.iter().any(|e| e.id == *id)).then(|| im(Msg::Confirm))),
        };
        let foot = shelf::buttons(vec![ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(im(Msg::Cancel)).into(), go.into()]);
        let middle = container(scrollable(container(middle).padding(Padding { right: 10.0, ..Padding::ZERO })).style(theme::scroll_dark)).max_height((room.height - 200.0).max(180.0));
        container(column![theme::heading(&heading, 22.0), middle, foot].spacing(16)).padding(26).width(width).style(theme::panel).into()
    })
    .width(Length::Shrink)
    .height(Length::Shrink);
    // In the middle of the window (it stuck to the top left corner), solid to the pointer.
    ui::centered(dialog)
}

/// The folder chooser of "Neues Notizbuch": a search, then none, the ones used lately and all
/// of them as a tree in a list (with many folders a strip of tiles was lost), a new one inside
/// the one chosen.
fn folders<'a>(app: &'a App, inc: &'a Incoming) -> Element<'a, Message> {
    let folder = inc.folder.as_str();
    let label = if folder.is_empty() { tr("Neuer Ordner") } else { tr("Neuer Unterordner") };
    let picker = library::folder_picker(app, folder, &inc.folder_query, |f| im(Msg::Folder(f)), |q| im(Msg::FolderQuery(q)), (label, inc.new_folder.is_some(), im(Msg::NewFolder(inc.new_folder.is_none()))), "import");
    let mut col = column![picker].spacing(8);
    if let Some(name) = &inc.new_folder {
        let hint = if folder.is_empty() { tr("Name des Ordners").to_string() } else { trf("Neuer Ordner in „{}“", &[&shelf::name(folder)]) };
        let ready = !shelf::folder_name(name).is_empty();
        col = col.push(
            row![
                container(widgets::on_escape(ui::field(&hint, name).id(new_folder_id()).on_input(|t| im(Msg::NewFolderName(t))).on_submit(im(Msg::MakeFolder)), im(Msg::NewFolder(false)))).width(Length::Fill),
                ui::btn(tr("Anlegen"), Kind::Secondary).on_press_maybe(ready.then(|| im(Msg::MakeFolder))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    col.into()
}

/// The notebooks to append to: a search, then covers with title and folder; the one picked
/// lit, the open one says so.
fn notebooks<'a>(app: &'a App, inc: &'a Incoming) -> Element<'a, Message> {
    let search = widgets::on_escape(ui::field(tr("Notizbuch suchen"), &inc.query).id(search_id()).on_input(|t| im(Msg::Query(t))), im(Msg::Cancel));
    let mut list = column![].spacing(4);
    // (Six: where the pages go comes below.)
    let shown = candidates(app, inc, 6);
    if shown.is_empty() {
        list = list.push(text(tr("Kein Notizbuch gefunden.")).size(13).color(theme::p().muted));
    }
    for e in shown {
        let on = inc.to == To::Append(e.id.clone());
        let open = inc.here.as_ref().is_some_and(|(h, _)| *h == e.id);
        let sub = match (open, e.folder.is_empty()) {
            (true, _) => tr("Gerade offen").to_string(),
            (false, true) => trf("{} Seiten", &[&e.sheets]),
            (false, false) => format!("{} · {}", e.folder.replace('/', " › "), trf("{} Seiten", &[&e.sheets])),
        };
        let words = column![text(fit(&e.title, 48)).size(15).font(theme::title_font()).color(theme::p().text), text(sub).size(12).color(theme::p().muted)].spacing(2).width(Length::Fill);
        let mut r = row![library::cover_art(app, &e.id, &e.cover, &e.title, 34.0, 46.0, Site::Dialog), words].spacing(14).align_y(Alignment::Center);
        if on {
            r = r.push(ui::glyph(Glyph::Check, theme::p().accent, 18.0));
        }
        list = list.push(container(button(r).padding([6, 10]).width(Length::Fill).on_press(im(Msg::Append(e.id.clone()))).style(theme::option(on))).id(notebook_id(&e.id)));
    }
    column![theme::caption(tr("An Notizbuch anhängen")), search, list, Space::new().height(2)].spacing(10).into()
}

// --- what it does ------------------------------------------------------------------------------

impl App {
    pub(crate) fn on_incoming(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Add(path) => self.incoming_add(path),
            Msg::Cancel => self.incoming = None,
            Msg::Confirm => {
                if let Some(inc) = self.incoming.take() {
                    return self.take_in(inc);
                }
            }
            Msg::Append(id) => {
                // Another notebook: the pages go after its page in view if it is the open one, else
                // at its end; its pages for the strip.
                let pages = self.page_refs_of(&id);
                let Some(inc) = &mut self.incoming else { return Task::none() };
                if inc.pdfs_only() && !id.is_empty() {
                    if inc.to != To::Append(id.clone()) {
                        let here = inc.here.as_ref().filter(|(h, _)| *h == id).and_then(|(_, n)| n.clone());
                        inc.place = crate::pdf_pick::default_place(here.as_deref());
                        inc.pages = pages;
                    }
                    inc.to = To::Append(id);
                }
            }
            _ => {
                let Some(inc) = &mut self.incoming else { return Task::none() };
                match m {
                    Msg::Title(i, t) => {
                        if let Some(f) = inc.files.get_mut(i) {
                            f.title = t;
                        }
                    }
                    Msg::Remove(i) => {
                        if i < inc.files.len() && inc.files.len() > 1 {
                            inc.files.remove(i);
                        }
                    }
                    Msg::New => inc.to = To::New,
                    Msg::Folder(f) => {
                        inc.to = To::New;
                        inc.folder = f;
                        inc.new_folder = None;
                        inc.folder_query.clear();
                    }
                    Msg::FolderQuery(q) => inc.folder_query = q,
                    Msg::NewFolder(on) => {
                        inc.new_folder = on.then(String::new);
                        if on {
                            return iced::widget::operation::focus(new_folder_id());
                        }
                    }
                    Msg::NewFolderName(t) => inc.new_folder = Some(t),
                    Msg::MakeFolder => {
                        let typed = inc.new_folder.as_deref().map(shelf::folder_name).unwrap_or_default();
                        let path = shelf::join(&inc.folder, &typed);
                        if typed.is_empty() || path.is_empty() {
                            return Task::none();
                        }
                        inc.folder = path.clone();
                        inc.new_folder = None;
                        if !self.entries.iter().any(|e| e.folder == path) {
                            self.shelf.empty.insert(path.clone());
                            self.shelf.made.insert(path);
                            self.keep_made();
                        }
                    }
                    Msg::Append(_) => {}
                    Msg::Place(pl) => inc.place = pl,
                    Msg::Query(q) => inc.query = q,
                    Msg::Add(_) | Msg::Cancel | Msg::Confirm => {}
                }
            }
        }
        Task::none()
    }

    /// The main pages of notebook `id` (the pane's when it is open, else read from the library).
    fn page_refs_of(&self, id: &str) -> Vec<crate::pdf_pick::PageRef> {
        if let Screen::Notebook(s) = &self.screen
            && let Some(o) = s.panes.iter().find(|o| o.id == id)
        {
            return crate::pdf_pick::page_refs(&o.nb);
        }
        self.lib.load_notebook(id).map(|nb| crate::pdf_pick::page_refs(&nb)).unwrap_or_default()
    }

    /// A file came: the dialog opens with it, or lists it with the ones already there.
    fn incoming_add(&mut self, path: PathBuf) {
        let Some(kind) = kind_of(&path) else { return };
        let file = File { title: title_of(&path), path, kind };
        if let Some(inc) = &mut self.incoming {
            if !inc.files.iter().any(|f| f.path == file.path) {
                inc.files.push(file);
            }
            // A notebook isn't appended to a notebook.
            if !inc.pdfs_only() {
                inc.to = To::New;
            }
            return;
        }
        // Preselected: the open notebook (after its page in view), else the folder open in
        // the library; a new notebook from inside one goes beside it, into its folder.
        let here = self.pane().filter(|o| !self.read_only_nb(&o.id)).map(|o| {
            let node = o.pages.index_of_number(o.pages.current_number(&o.camera)).map(|i| o.pages.pages[i].placed.node.clone());
            (o.id.clone(), node)
        });
        let folder = match (&self.screen, &self.shelf.pick) {
            (Screen::Notebook(_), _) => self.pane().map(|o| o.nb.folder()).unwrap_or_default(),
            (Screen::Library, Pick::Folder(f)) => f.clone(),
            _ => String::new(),
        };
        let to = match (&here, kind) {
            (Some((id, _)), FileKind::Pdf) => To::Append(id.clone()),
            _ => To::New,
        };
        let place = crate::pdf_pick::default_place(here.as_ref().and_then(|(_, n)| n.as_deref()));
        let pages = match &to {
            To::Append(id) => self.page_refs_of(id),
            To::New => Vec::new(),
        };
        self.incoming = Some(Incoming { files: vec![file], to, folder, new_folder: None, folder_query: String::new(), query: String::new(), here, place, pages });
        self.show_pdf_import = false;
        self.show_imports = false;
    }

    /// Does what the dialog says: new notebooks in the folder (one alone is opened), or the
    /// pages appended to a notebook.
    fn take_in(&mut self, inc: Incoming) -> Task<Message> {
        let chapters = if self.settings.pdf_chapters { 2 } else { 0 };
        match inc.to.clone() {
            To::New => {
                let mut made: Vec<String> = Vec::new();
                for f in &inc.files {
                    let r = match f.kind {
                        FileKind::Pdf => self.new_from_pdf(f, &inc.folder, chapters),
                        FileKind::Bundle => self.bundle_into(f, &inc.folder),
                    };
                    match r {
                        Ok(id) => made.push(id),
                        Err(e) => self.say(trf("Import fehlgeschlagen: {}", &[&e])),
                    }
                }
                self.refresh();
                self.keep_made();
                match made.as_slice() {
                    [] => {}
                    [one] => {
                        let one = one.clone();
                        if let Err(e) = self.open(&one) {
                            self.say(e);
                        }
                    }
                    many => {
                        // Several: the library shows the folder they went into.
                        let n = many.len();
                        if matches!(self.screen, Screen::Library) {
                            self.shelf.pick = if inc.folder.is_empty() { Pick::All } else { Pick::Folder(inc.folder.clone()) };
                            self.shelf.query.clear();
                        }
                        self.say(if inc.folder.is_empty() { trf("{} Notizbücher angelegt", &[&n]) } else { trf("{} Notizbücher in „{}“ angelegt", &[&n, &shelf::name(&inc.folder)]) });
                    }
                }
            }
            To::Append(id) => self.append_pdfs(&id, &inc, chapters),
        }
        Task::none()
    }

    /// A new notebook titled as typed, in `folder`, with the PDF's pages; its id. A PDF that
    /// can't be read leaves no empty notebook behind.
    fn new_from_pdf(&mut self, f: &File, folder: &str, chapters: usize) -> Result<String, String> {
        let pdf = self.pdf.clone().ok_or_else(|| trf("PDF geht nicht: {} fehlt", &[&crate::pdf::PDFIUM]))?;
        let bytes = std::fs::read(&f.path).map_err(|e| trf("Nicht lesbar: {}", &[&e]))?;
        let title = if f.title.trim().is_empty() { title_of(&f.path) } else { f.title.trim().to_string() };
        let nb = self.lib.create_notebook(&title).map_err(|e| e.to_string())?;
        let id = nb.id();
        let done = (if folder.is_empty() { Ok(()) } else { nb.set_folder(folder).map_err(|e| e.to_string()) }).and_then(|_| pdf.import(&self.lib, &nb, bytes, None, 0, chapters));
        if let Err(e) = done {
            let _ = self.lib.trash_notebook(&id);
            return Err(e);
        }
        Ok(id)
    }

    /// A `.n0te` file taken in (merged with the copy here if there is one); a notebook new here
    /// goes into `folder`. Its id.
    fn bundle_into(&mut self, f: &File, folder: &str) -> Result<String, String> {
        let bytes = std::fs::read(&f.path).map_err(|e| trf("Nicht lesbar: {}", &[&e]))?;
        let before: std::collections::HashSet<String> = self.lib.notebook_ids().unwrap_or_default().into_iter().collect();
        let id = self.lib.import_bundle(&bytes).map_err(|e| e.to_string())?;
        if !before.contains(&id) && !folder.is_empty() {
            let nb = self.lib.load_notebook(&id).map_err(|e| e.to_string())?;
            nb.set_folder(folder).map_err(|e| e.to_string())?;
            self.lib.save_notebook(&nb).map_err(|e| e.to_string())?;
        }
        Ok(id)
    }

    /// The PDFs' pages into notebook `id`: after the page in view when it is the open one, else
    /// at its end; the files in their order.
    fn append_pdfs(&mut self, id: &str, inc: &Incoming, chapters: usize) {
        let Some(pdf) = self.pdf.clone() else { return self.say(trf("PDF geht nicht: {} fehlt", &[&crate::pdf::PDFIUM])) };
        if self.read_only_nb(id) {
            return self.say(tr("Nur lesen: Seiten ändert, wer dich eingeladen hat"));
        }
        // The notebook on screen shares its document with the panes; another is read here.
        let shown = match &self.screen {
            Screen::Notebook(s) => s.panes.iter().find(|o| o.id == id).map(|o| o.nb.clone()),
            Screen::Library => None,
        };
        let nb = match shown.clone() {
            Some(nb) => nb,
            None => match self.lib.load_notebook(id) {
                Ok(nb) => std::rc::Rc::new(nb),
                Err(e) => return self.say(trf("Import fehlgeschlagen: {}", &[&e])),
            },
        };
        // Where the dialog says: at the start, after a page, at the end.
        let (parent, index) = n0te_core::import::position(&nb.outline(true), &inc.place);
        // Last file first at the same place: they end up in the order given.
        let mut pages = 0;
        for f in inc.files.iter().rev() {
            let r = std::fs::read(&f.path).map_err(|e| trf("Nicht lesbar: {}", &[&e])).and_then(|bytes| pdf.import(&self.lib, &nb, bytes, parent.as_deref(), index, chapters));
            match r {
                Ok(n) => pages += n,
                Err(e) => self.say(trf("Import fehlgeschlagen: {}", &[&e])),
            }
        }
        if pages == 0 {
            return;
        }
        let title = nb.title();
        if shown.is_some() {
            self.saved_here(id);
            self.relayout_book(id);
            self.changed(id, None);
        } else {
            self.refresh();
        }
        self.say(trf("{} Seiten an „{}“ angehängt", &[&pages, &title]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_come_from_the_file_name() {
        assert_eq!(title_of(Path::new("/tmp/Vorlesung_03.pdf")), "Vorlesung 03");
        assert_eq!(kind_of(Path::new("a.PDF")), Some(FileKind::Pdf));
        assert_eq!(kind_of(Path::new("a.n0te")), Some(FileKind::Bundle));
        assert_eq!(kind_of(Path::new("a.png")), None);
    }
}
