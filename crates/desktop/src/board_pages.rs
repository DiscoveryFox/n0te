//! "In Seiten umwandeln …" on a board (its page menu): the dialog that turns it into ordinary
//! pages — several pages of a format in a grid (rows main pages, columns side pages) or one
//! page as large as the content — and doing it (n0te_core::board), one step to take back.

use iced::widget::{column, container, row, text};
use iced::{Alignment, Element, Length, Task};
use n0te_core::board::{self, Split};
use n0te_core::format;
use n0te_core::ink::Rect;
use n0te_core::notebook::Background;

use crate::app::{App, Message};
use crate::i18n::{tr, trc, trf};
use crate::theme;
use crate::ui::{self, Kind};

/// The formats offered for the grid.
pub const FORMATS: [&str; 3] = ["a4", "a5", "letter"];

/// The dialog's state (in [`App::board_pages`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Dialog {
    pub notebook: String,
    pub node: String,
    pub sheet_id: String,
    /// What is on the board, with boxes (read once when the dialog opens).
    pub objects: Vec<(String, Rect)>,
    /// "Eine Seite" (else several in a grid).
    pub one: bool,
    pub format: &'static str,
    pub landscape: bool,
    pub paper: Background,
}

impl Dialog {
    pub fn split(&self) -> Split {
        if self.one {
            return Split::One;
        }
        let f = format::FORMATS.iter().find(|f| f.id == self.format).unwrap_or(&format::FORMATS[0]);
        let (width, height) = format::oriented(f.width, f.height, self.landscape);
        Split::Grid { width, height }
    }

    /// What the choice makes (None: nothing on the board, or too large for one page).
    pub fn plan(&self) -> Option<board::Plan> {
        board::plan_objects(self.objects.clone(), self.split()).ok()
    }

    pub fn fits_one(&self) -> bool {
        board::one_page_size_of(&self.objects).is_some_and(|(w, h)| w <= format::MAX_PT && h <= format::MAX_PT)
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Opens the dialog for the board with this node and sheet.
    Open(String, String),
    One(bool),
    Format(&'static str),
    Landscape(bool),
    Paper(Background),
    Convert,
    Cancel,
}

fn bm(m: Msg) -> Message {
    Message::BoardPages(m)
}

/// The spacing a paper gets (pt), as for new pages.
fn spacing_for(b: Background) -> f32 {
    match b {
        Background::Grid => 17.0,
        Background::Dots => 20.0,
        _ => 22.0,
    }
}

/// The dialog (BoardToPages): the two ways as tiles, the format and paper, what it makes.
pub fn view<'a>(d: &'a Dialog) -> Element<'a, Message> {
    let one_size = board::one_page_size_of(&d.objects);
    let fits = d.fits_one();
    let one_sub = match one_size {
        Some((w, h)) if fits => trf("{} × {} mm, so groß wie der Inhalt", &[&format!("{:.0}", format::pt_to_mm(w)), &format!("{:.0}", format::pt_to_mm(h))]),
        Some(_) => tr("Zu groß für eine Seite (über 5 m)").to_string(),
        None => String::new(),
    };
    let tiles = row![
        ui::scope_tile(tr("Mehrere Seiten"), tr("Im Raster: Reihen werden Seiten, Spalten Seitenblätter"), !d.one, bm(Msg::One(false))),
        ui::scope_tile(tr("Eine Seite"), &one_sub, d.one, bm(Msg::One(true))),
    ]
    .spacing(10)
    .height(80);
    let mut col = column![theme::heading(tr("Board in Seiten umwandeln"), 22.0), tiles].spacing(14);
    if !d.one {
        let mut formats = row![].spacing(6).align_y(Alignment::Center);
        for id in FORMATS {
            let f = format::FORMATS.iter().find(|f| f.id == id).expect("format");
            formats = formats.push(ui::small_choice(tr(f.name), d.format == id).on_press(bm(Msg::Format(id))));
        }
        formats = formats.push(container(text("")).width(12));
        formats = formats.push(ui::small_choice(tr("Hoch"), !d.landscape).on_press(bm(Msg::Landscape(false))));
        formats = formats.push(ui::small_choice(tr("Quer"), d.landscape).on_press(bm(Msg::Landscape(true))));
        col = col.push(column![theme::caption("Format"), formats].spacing(8));
    }
    let mut papers = row![].spacing(8);
    for (b, label) in [(Background::Blank, tr("Leer")), (Background::Lines, tr("Linien")), (Background::Grid, tr("Kästchen")), (Background::Dots, trc("paper", "Punkte"))] {
        papers = papers.push(ui::choice(label, d.paper == b).on_press(bm(Msg::Paper(b))));
    }
    col = col.push(column![theme::caption(tr("Papier")), papers.wrap().vertical_spacing(8)].spacing(8));
    let plan = d.plan();
    let what = match &plan {
        Some(p) if p.pages() == 1 => tr("Ergibt eine Seite.").to_string(),
        Some(p) if p.columns() <= 1 => trf("Ergibt {} Seiten untereinander.", &[&p.pages()]),
        Some(p) => trf("Ergibt {} Seiten: {} Reihen, bis zu {} nebeneinander (Seitenblätter).", &[&p.pages(), &p.rows.len(), &p.columns()]),
        None if board::bounds_of(&d.objects).is_none() => tr("Das Board ist leer.").to_string(),
        None if d.one => tr("Zu groß für eine Seite: mehrere Seiten nehmen.").to_string(),
        None => {
            let Split::Grid { width, height } = d.split() else { unreachable!("grid") };
            trf("Zu viele Seiten ({}, höchstens {}): ein größeres Format oder „Eine Seite“ nehmen.", &[&board::grid_pages(&d.objects, width, height), &board::MAX_PAGES])
        }
    };
    col = col.push(text(what).size(14).color(theme::p().text));
    col = col.push(text(tr("Alles kommt ganz auf die Seite, auf der seine Mitte liegt. Das Board verschwindet; Rückgängig holt es zurück.")).size(12).color(theme::p().muted));
    let go = ui::btn(tr("Umwandeln"), Kind::Primary).on_press_maybe(plan.is_some().then(|| bm(Msg::Convert)));
    col = col.push(crate::shelf::buttons(vec![ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(bm(Msg::Cancel)).into(), go.into()]));
    // In the middle of the window, solid to the pointer.
    ui::centered(container(col).padding(26).width(Length::Fixed(600.0)).style(theme::panel))
}

impl App {
    pub(crate) fn on_board_pages(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Open(node, sheet_id) => {
                let Some(o) = self.pane() else { return Task::none() };
                if self.read_only_nb(&o.id) {
                    self.say(tr("Nur lesen: Seiten ändert, wer dich eingeladen hat"));
                    return Task::none();
                }
                let notebook = o.id.clone();
                self.page_panel = false;
                self.chrome.menu = None;
                // What was just written on the board counts too.
                self.save_all();
                crate::saver::flush();
                let objects = match self.lib.load_sheet(&notebook, &sheet_id) {
                    Ok(s) => s.object_boxes(),
                    Err(e) => {
                        self.say(trf("Seite nicht lesbar: {}", &[&e]));
                        return Task::none();
                    }
                };
                self.board_pages = Some(Dialog { notebook, node, sheet_id, objects, one: false, format: "a4", landscape: false, paper: Background::Dots });
            }
            Msg::Cancel => self.board_pages = None,
            Msg::Convert => {
                if let Some(d) = self.board_pages.take() {
                    self.convert_board(d);
                }
            }
            m => {
                let Some(d) = &mut self.board_pages else { return Task::none() };
                match m {
                    Msg::One(one) => d.one = one && d.fits_one(),
                    Msg::Format(f) => d.format = f,
                    Msg::Landscape(l) => d.landscape = l,
                    Msg::Paper(p) => d.paper = p,
                    Msg::Open(..) | Msg::Cancel | Msg::Convert => {}
                }
            }
        }
        Task::none()
    }

    /// Makes the pages: they take the board's place (one step "Rückgängig" takes back), the
    /// view goes to the first of them.
    fn convert_board(&mut self, d: Dialog) {
        self.save_all();
        crate::saver::flush();
        let board = match self.lib.load_sheet(&d.notebook, &d.sheet_id) {
            Ok(b) => b,
            Err(e) => return self.say(trf("Seite nicht lesbar: {}", &[&e])),
        };
        let plan = match board::plan(&board, d.split()) {
            Ok(p) => p,
            Err(e) => return self.say(trf("Nicht geändert: {}", &[&e])),
        };
        let Some(key) = self.pane_showing(&d.notebook) else { return };
        let lib = self.lib.clone();
        let mut made: Option<Vec<Vec<String>>> = None;
        self.in_pane(key, |app| {
            app.edit_notebook(|nb| {
                made = Some(board::convert(&lib, nb, &d.notebook, &d.node, &board, &plan, d.paper, spacing_for(d.paper))?);
                Ok(())
            })
        });
        let Some(made) = made else { return };
        self.undo_delete = Some(d.notebook.clone());
        let pages: usize = made.iter().map(Vec::len).sum();
        self.say(if pages == 1 { tr("Board ist jetzt eine Seite").to_string() } else { trf("Board ist jetzt {} Seiten", &[&pages]) });
        // The first new page, as wide as the view allows.
        let first = made.first().and_then(|r| r.first()).cloned();
        if let (Some(first), Some(o)) = (first, self.in_pane_mut(key)) {
            if o.pages.board.is_some() {
                o.pages.board = None;
            }
            if let Some(i) = o.pages.page_of_sheet(&first) {
                let w = o.pages.pages[i].placed.rect.width().max(1.0);
                let zoom = (o.camera.viewport.width * 0.8 / w).clamp(crate::pages::MIN_ZOOM, 1.5);
                let cam = crate::pages::Camera { zoom, ..o.camera };
                o.camera = o.pages.camera_for(i, &cam);
            }
        }
    }

    fn in_pane_mut(&mut self, key: crate::split::PaneKey) -> Option<&mut crate::app::Open> {
        match &mut self.screen {
            crate::app::Screen::Notebook(s) => s.pane_mut(key),
            crate::app::Screen::Library => None,
        }
    }
}
