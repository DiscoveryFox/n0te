//! The formula reader in n0te Laptop and n0te Tablet: getting it (Settings › Text & Formeln: one
//! tap, about 120 MB, then offline) and reading handwriting into LaTeX (n0te Tablet's lasso:
//! "Formel"). The tablet's own requests are answered by the sync service with the same reader
//! (n0te_sync::recognize).

use std::sync::atomic::{AtomicBool, Ordering};

use iced::widget::{column, container, row, text, text_input, Space};
use iced::{Alignment, Element, Length, Task};
use n0te_core::ink::{self, Rect};
use n0te_formula::files;

use crate::app::{App, Message};
use crate::i18n::{tr, trf};
use crate::theme::p;
use crate::ui::{self, Kind};

#[derive(Debug, Clone)]
pub enum Msg {
    Install,
    Progress(u64, u64),
    Installed(Result<(), String>),
    Cancel,
    Remove,
    /// Read the lasso's handwriting (n0te Tablet).
    Read,
    Done(Result<(String, String), String>),
    Edit(String),
    /// Put the formula on the page: below the handwriting, or in its place (true).
    Place(bool),
    Copy,
    Close,
}

/// What a reading found: where the handwriting is and the LaTeX (editable before it goes on
/// the page).
#[derive(Debug, Clone)]
pub struct Found {
    pub notebook: String,
    pub sheet: String,
    pub ids: Vec<String>,
    pub bounds: Rect,
    pub latex: String,
    pub engine: String,
}

#[derive(Debug, Default)]
pub struct State {
    /// The download running: bytes so far, all.
    pub loading: Option<(u64, u64)>,
    pub error: Option<String>,
    /// The selection being read (to put the result where it was).
    pub reading: Option<crate::tablet::Selection>,
    pub found: Option<Found>,
}

static CANCEL: AtomicBool = AtomicBool::new(false);

/// Where the reader lives on this computer.
pub fn model_dir() -> std::path::PathBuf {
    files::dir(&n0te_platform::paths::models_dir())
}

pub fn installed() -> bool {
    files::installed(&model_dir())
}

/// "120 MB".
fn size_label() -> String {
    format!("{} MB", (files::total_bytes() as f64 / 1_000_000.0).round())
}

impl App {
    pub(crate) fn on_formula(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Install => {
                if self.formula.loading.is_some() {
                    return Task::none();
                }
                CANCEL.store(false, Ordering::Relaxed);
                self.formula.error = None;
                self.formula.loading = Some((0, files::total_bytes()));
                let (tx, rx) = iced::futures::channel::mpsc::unbounded();
                std::thread::spawn(move || {
                    let shown = std::cell::Cell::new(u64::MAX);
                    let r = files::install(
                        &model_dir(),
                        &|done, all| {
                            // About every percent, not for every chunk.
                            let pct = done * 100 / all.max(1);
                            if pct != shown.get() {
                                shown.set(pct);
                                let _ = tx.unbounded_send(Msg::Progress(done, all));
                            }
                        },
                        &CANCEL,
                    );
                    let _ = tx.unbounded_send(Msg::Installed(r.map_err(|e| e.to_string())));
                });
                return Task::run(rx, Message::Formula);
            }
            Msg::Progress(done, all) => {
                if self.formula.loading.is_some() {
                    self.formula.loading = Some((done, all));
                }
            }
            Msg::Installed(r) => {
                self.formula.loading = None;
                match r {
                    Ok(()) => self.say(tr("Formel-Leser bereit: Handschrift wird jetzt auf diesem Gerät gelesen")),
                    Err(e) => self.formula.error = Some(e),
                }
            }
            Msg::Cancel => CANCEL.store(true, Ordering::Relaxed),
            Msg::Remove => match files::remove(&model_dir()) {
                Ok(()) => self.say(tr("Formel-Leser entfernt")),
                Err(e) => self.formula.error = Some(e.to_string()),
            },
            Msg::Read => return self.read_selection(),
            Msg::Done(r) => {
                let sel = self.formula.reading.take();
                match (r, sel) {
                    (Ok((latex, engine)), Some(sel)) => {
                        self.status = None;
                        self.formula.found = Some(Found { notebook: sel.notebook, sheet: sel.sheet, ids: sel.ids, bounds: sel.bounds, latex, engine });
                    }
                    (Err(e), _) => self.say(trf("Formel: {}", &[&e])),
                    _ => {}
                }
            }
            Msg::Edit(s) => {
                if let Some(f) = &mut self.formula.found {
                    f.latex = s;
                }
            }
            Msg::Place(replace) => {
                let Some(f) = self.formula.found.take() else { return Task::none() };
                let latex = f.latex.trim().to_string();
                if latex.is_empty() {
                    return Task::none();
                }
                let b = f.bounds;
                let y = if replace { b.y0 } else { b.y1 + 10.0 };
                let ids = f.ids.clone();
                self.edit_tracked(&f.notebook, &f.sheet, |s| {
                    s.add_text_box(b.x0, y, (b.x1 - b.x0).max(160.0), 16.0, &format!("$${latex}$$"))?;
                    if replace {
                        s.remove(&ids)?;
                    }
                    Ok(())
                });
                if replace {
                    self.tablet.selection = None;
                }
            }
            Msg::Copy => {
                if let Some(f) = &self.formula.found {
                    let latex = f.latex.clone();
                    self.say(tr("LaTeX kopiert"));
                    return iced::clipboard::write(latex);
                }
            }
            Msg::Close => self.formula.found = None,
        }
        Task::none()
    }

    /// The lasso's strokes as a picture, read on a worker thread (the first formula loads the
    /// model: a few seconds).
    fn read_selection(&mut self) -> Task<Message> {
        let Some(sel) = self.tablet.selection.clone() else { return Task::none() };
        let Some(sheet) = self.tablet_sheet(&sel.notebook, &sel.sheet) else { return Task::none() };
        let strokes: Vec<_> = sheet.strokes_in(None).into_iter().filter(|s| sel.ids.contains(&s.id) && s.brush.base_kind() != ink::KIND_FILL).collect();
        // Only the handwriting is read, and only it is replaced: pictures, graphs and text the
        // lasso took too stay where they are.
        let bounds = strokes.iter().fold(Rect::EMPTY, |r, s| r.union(&s.bounds));
        let Some(png) = picture(&strokes, bounds) else { return Task::none() };
        let mut sel = sel;
        sel.ids = strokes.iter().map(|s| s.id.clone()).collect();
        sel.bounds = bounds;
        sel.frame = None;
        sel.text = false;
        self.formula.reading = Some(sel);
        self.say(tr("Lese die Formel …"));
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(read_via_service(&png));
        });
        Task::perform(rx, |r| Message::Formula(Msg::Done(r.unwrap_or_else(|_| Err(tr("abgebrochen").into())))))
    }
}

/// The service reads it (n0bridge's engine on Linux first, else this reader): its answer is the
/// LaTeX and, on the last line, "(engine)".
fn read_via_service(png: &[u8]) -> Result<(String, String), String> {
    let dir = n0te_platform::paths::cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("formula-{}.png", std::process::id()));
    std::fs::write(&path, png).map_err(|e| e.to_string())?;
    let r = crate::live::request_within(&["latex", &path.to_string_lossy()], std::time::Duration::from_secs(120));
    let _ = std::fs::remove_file(&path);
    let out = r?;
    let (latex, engine) = out.trim().rsplit_once('\n').unwrap_or((out.trim(), ""));
    Ok((latex.trim().to_string(), engine.trim().trim_start_matches('(').trim_end_matches(')').to_string()))
}

/// Strokes of the area `b` (sheet points) as a PNG: dark ink on white, the longer side about
/// 900 px, a margin all round (what the reader sees best).
pub fn picture(strokes: &[n0te_core::sheet::Stroke], b: Rect) -> Option<Vec<u8>> {
    let (w, h) = (b.x1 - b.x0, b.y1 - b.y0);
    if strokes.is_empty() || !(w > 0.0 || h > 0.0) {
        return None;
    }
    let k = (900.0 / w.max(h).max(1.0)).min(8.0);
    let margin = 24.0;
    let (pw, ph) = (((w * k) + 2.0 * margin).ceil() as u32, ((h * k) + 2.0 * margin).ceil() as u32);
    let mut pix = tiny_skia::Pixmap::new(pw.max(16), ph.max(16))?;
    pix.fill(tiny_skia::Color::WHITE);
    let t = tiny_skia::Transform::from_row(k, 0.0, 0.0, k, margin - b.x0 * k, margin - b.y0 * k);
    let mut paint = tiny_skia::Paint { anti_alias: true, ..Default::default() };
    paint.set_color(tiny_skia::Color::from_rgba8(20, 20, 24, 255));
    for s in strokes {
        if s.brush.base_kind() == ink::KIND_FILL {
            continue;
        }
        let poly = ink::outline(&s.points, &s.brush);
        if poly.len() < 6 {
            continue;
        }
        let mut pb = tiny_skia::PathBuilder::new();
        pb.move_to(poly[0], poly[1]);
        for q in poly[2..].chunks_exact(2) {
            pb.line_to(q[0], q[1]);
        }
        pb.close();
        if let Some(path) = pb.finish() {
            pix.fill_path(&path, &paint, tiny_skia::FillRule::Winding, t, None);
        }
    }
    pix.encode_png().ok()
}

/// Settings › Text & Formeln: get the reader, see how far, remove it.
pub fn card(app: &App) -> Element<'_, Message> {
    let st = &app.formula;
    let body: Element<'_, Message> = if let Some((done, all)) = st.loading {
        let pct = done * 100 / all.max(1);
        row![
            text(trf("Lädt … {} %", &[&pct])).size(13).width(Length::Fill),
            ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(Message::Formula(Msg::Cancel)),
        ]
        .align_y(Alignment::Center)
        .into()
    } else if installed() {
        row![
            text(trf("Bereit · {}", &[&files::NAME])).size(13).width(Length::Fill),
            ui::btn(tr("Entfernen"), Kind::Quiet).on_press(Message::Formula(Msg::Remove)),
        ]
        .align_y(Alignment::Center)
        .into()
    } else {
        let mut c = column![row![
            text(tr("Nicht geladen")).size(13).color(p().muted).width(Length::Fill),
            ui::btn(&trf("Laden ({})", &[&size_label()]), Kind::Primary).on_press(Message::Formula(Msg::Install)),
        ]
        .align_y(Alignment::Center)]
        .spacing(6);
        if let Some(e) = &st.error {
            c = c.push(text(trf("Ging nicht: {}", &[e])).size(12).color(p().muted));
        }
        c.into()
    };
    crate::settings_ui::card(
        tr("Formel-Leser (Handschrift → LaTeX)"),
        Some(tr("Liest handgeschriebene Formeln auf diesem Gerät: ohne Internet, ohne Konto, auch für das Tablet. Einmal laden, danach offline.")),
        body,
    )
}

/// The reading's result: the LaTeX to check and change, then onto the page.
pub fn dialog(app: &App) -> Option<Element<'_, Message>> {
    let f = app.formula.found.as_ref()?;
    let head = row![
        crate::theme::heading(tr("Formel"), 20.0),
        Space::new().width(Length::Fill),
        text(f.engine.clone()).size(12).color(p().muted),
    ]
    .align_y(Alignment::Center);
    let field = text_input("LaTeX", &f.latex).on_input(|s| Message::Formula(Msg::Edit(s))).on_submit(Message::Formula(Msg::Place(false))).size(15).padding(10);
    let buttons = row![
        ui::btn(tr("Schließen"), Kind::Quiet).on_press(Message::Formula(Msg::Close)),
        Space::new().width(Length::Fill),
        ui::btn(tr("Kopieren"), Kind::Secondary).on_press(Message::Formula(Msg::Copy)),
        ui::btn(tr("Ersetzen"), Kind::Secondary).on_press(Message::Formula(Msg::Place(true))),
        ui::btn(tr("Darunter einfügen"), Kind::Primary).on_press(Message::Formula(Msg::Place(false))),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let card = container(column![head, field, buttons].spacing(14)).padding(20).max_width(560).style(ui::menu_style);
    Some(container(card).center(Length::Fill).into())
}
