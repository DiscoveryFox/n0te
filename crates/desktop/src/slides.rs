//! Slide mode ("Folienmodus"), per pane: only the current slide shows. "Bearbeiten" keeps the
//! tools and the bars, the view fits one slide, Weiter/Zurück below it, the keys (Bild↑/↓, the
//! arrows, space) and a swipe past the slide go slide by slide, panning stays on it.
//! "Präsentieren": full screen without bars, a small floating cluster (‹ n/N ›, pen, laser,
//! eraser, ✕) and wide tap zones left and right; the pen still writes, guests follow as ever.
//! Slides are the main pages; with "Seitenblätter als Folien" also the side pages in reading
//! order (left ones, the page, right ones). A board is one slide (its content fitted).

use std::time::{Duration, Instant};

use iced::widget::{Space, container, mouse_area, row, stack, text};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::app::{App, Message, Open, Screen};
use crate::i18n::tr;
use crate::pages::{Camera, MAX_ZOOM, MIN_ZOOM};
use crate::theme::{self, p};
use crate::ui::{self, Glyph};

/// Slide mode of one pane (in [`Open::slides`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Slides {
    /// Full screen without bars ("Präsentieren"), else "Bearbeiten".
    pub present: bool,
    /// The slide shown (its sheet): stays the same slide when pages are added or folded.
    pub sheet: String,
    /// How far the view was pulled past the slide (px, across and down) and when last: a
    /// swipe or a scroll past it turns to the next or previous slide.
    pull: (f32, f32),
    pull_at: Option<Instant>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Slide mode on in the active pane (true: presenting), at the page in view.
    Start(bool),
    /// From presenting back to "Bearbeiten" (true) or slide mode off (false).
    Stop(bool),
    Next,
    Prev,
    First,
    Last,
    /// "Seitenblätter als Folien" on / off (kept in the settings).
    Sides(bool),
    /// Presenting: the laser (n0te Laptop: the mouse points while it is on).
    Laser,
}

pub fn sm(m: Msg) -> Message {
    Message::Slides(m)
}

/// How far a swipe or scroll pulls past the slide before it turns (part of the view).
const PULL: f32 = 0.22;
/// A pull older than this is forgotten (a new gesture starts from nothing).
const PULL_GAP: Duration = Duration::from_millis(450);
/// Room around a slide (px).
const MARGIN: f32 = 24.0;

/// The slides of pane `o`, in order: its main pages as laid out (folded groups' pages aren't
/// there), with `sides` the left side pages (outermost first), the page, the right ones.
pub fn list(o: &Open, sides: bool) -> Vec<String> {
    let pages = &o.pages.pages;
    let mut out = Vec::new();
    for main in pages.iter().filter(|p| p.placed.side == 0) {
        if sides {
            let mut left: Vec<_> = pages.iter().filter(|p| p.placed.main_node == main.placed.main_node && p.placed.side < 0).collect();
            left.sort_by_key(|p| p.placed.side);
            out.extend(left.into_iter().map(|p| p.placed.sheet_id.clone()));
        }
        out.push(main.placed.sheet_id.clone());
        if sides {
            let mut right: Vec<_> = pages.iter().filter(|p| p.placed.main_node == main.placed.main_node && p.placed.side > 0).collect();
            right.sort_by_key(|p| p.placed.side);
            out.extend(right.into_iter().map(|p| p.placed.sheet_id.clone()));
        }
    }
    out
}

/// The slide nearest the middle of the view (the page under it, else the main page in view).
fn slide_in_view(o: &Open, slides: &[String]) -> Option<String> {
    let c = o.camera;
    let (cx, cy) = (c.x + c.viewport.width / c.zoom / 2.0, c.y + c.viewport.height / c.zoom / 2.0);
    if let Some(p) = o.pages.sheet_at(cx, cy).filter(|p| slides.contains(&p.sheet_id)) {
        return Some(p.sheet_id.clone());
    }
    let n = o.pages.current_number(&c);
    o.pages.pages.iter().find(|p| p.placed.side == 0 && p.placed.number == n).map(|p| p.placed.sheet_id.clone()).or_else(|| slides.first().cloned())
}

/// The camera fitting slide `sheet` into the view (a board: its content, on its own).
fn fit(o: &mut Open, sheet: &str) -> Camera {
    let c = o.camera;
    let Some(i) = o.pages.page_of_sheet(sheet) else { return c };
    if o.pages.pages[i].placed.is_board() {
        if let Some(cam) = o.pages.enter_board(sheet, c) {
            return cam;
        }
    }
    o.pages.board = None;
    let r = o.pages.pages[i].placed.rect;
    let zoom = fit_zoom(c, r.width(), r.height());
    Camera { x: r.x0 + r.width() / 2.0 - c.viewport.width / zoom / 2.0, y: r.y0 + r.height() / 2.0 - c.viewport.height / zoom / 2.0, zoom, ..c }
}

fn fit_zoom(c: Camera, w: f32, h: f32) -> f32 {
    ((c.viewport.width - 2.0 * MARGIN) / w.max(1.0)).min((c.viewport.height - 2.0 * MARGIN) / h.max(1.0)).clamp(MIN_ZOOM, MAX_ZOOM)
}

/// Keeps the view `c` on the slide (zoomed in it may pan within it, never past its edges or
/// smaller than fitting it) and says whether it was pulled far enough past the slide to turn:
/// -1 back, 1 on, 0 stay.
pub fn keep(o: &mut Open, c: Camera) -> (Camera, i32) {
    let Some(sl) = o.slides.as_mut() else { return (c, 0) };
    // A board on its own is endless: it isn't held.
    if o.pages.board.is_some() || c.viewport.width <= 0.0 {
        return (c, 0);
    }
    let Some(i) = o.pages.page_of_sheet(&sl.sheet) else { return (c, 0) };
    let r = o.pages.pages[i].placed.rect;
    let min = fit_zoom(c, r.width(), r.height());
    let mut k = c;
    // The view changed size (full screen, a pane resized): the slide fits it again.
    if c.viewport != o.camera.viewport {
        k.zoom = min;
    }
    if k.zoom < min {
        // Zoomed out past the slide: it fits again, around its middle.
        k.zoom = min;
    }
    let (vw, vh) = (k.viewport.width / k.zoom, k.viewport.height / k.zoom);
    let m = MARGIN / k.zoom;
    let hold = |x: f32, lo: f32, hi: f32, view: f32| if hi - lo <= view { (lo + hi) / 2.0 - view / 2.0 } else { x.clamp(lo - m, hi + m - view) };
    k.x = hold(k.x, r.x0, r.x1, vw);
    k.y = hold(k.y, r.y0, r.y1, vh);
    // Pulled past it (only at the fitting zoom: zoomed in, panning is looking around).
    let now = Instant::now();
    if sl.pull_at.is_none_or(|t| now.duration_since(t) > PULL_GAP) {
        sl.pull = (0.0, 0.0);
    }
    let fitted = (c.zoom - min).abs() < min * 0.02;
    let (dx, dy) = ((c.x - k.x) * k.zoom, (c.y - k.y) * k.zoom);
    if fitted && c.zoom == o.camera.zoom && (dx.abs() > 0.5 || dy.abs() > 0.5) {
        sl.pull.0 += dx;
        sl.pull.1 += dy;
        sl.pull_at = Some(now);
    }
    let turn = if sl.pull.0.abs() > c.viewport.width * PULL {
        sl.pull.0.signum() as i32
    } else if sl.pull.1.abs() > c.viewport.height * PULL {
        sl.pull.1.signum() as i32
    } else {
        0
    };
    if turn != 0 {
        sl.pull = (0.0, 0.0);
        sl.pull_at = None;
    }
    (k, turn)
}

// --- the controls ------------------------------------------------------------------------------

/// The bar under the slide while editing: ‹ Zurück · n / N · Weiter ›, Präsentieren, ✕.
pub fn bar<'a>(app: &'a App, o: &'a Open) -> Element<'a, Message> {
    let key = o.key;
    let route = move |m: Msg| crate::split::route(key, sm(m));
    let slides = list(o, app.settings.slides_sides);
    let at = o.slides.as_ref().and_then(|s| slides.iter().position(|x| *x == s.sheet)).unwrap_or(0);
    let r = row![
        ui::bar_btn(Glyph::ArrowLeft, tr("Zurück"), (at > 0).then(|| route(Msg::Prev))),
        container(text(format!("{} / {}", at + 1, slides.len().max(1))).font(theme::meta_font()).size(13).color(p().text)).padding([0, 10]),
        ui::bar_btn(Glyph::ArrowRight, tr("Weiter"), (at + 1 < slides.len()).then(|| route(Msg::Next))),
        ui::bar_divider(),
        ui::bar_btn(Glyph::Maximize, tr("Präsentieren"), Some(route(Msg::Start(true)))),
        ui::bar_btn(Glyph::Close, tr("Beenden"), Some(route(Msg::Stop(false)))),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    container(container(r).padding([6, 10]).style(ui::bar_style(22.0))).align_bottom(Length::Fill).center_x(Length::Fill).padding(Padding { bottom: 16.0, ..Padding::ZERO }).into()
}

/// The presenting pane: the slide alone over the whole window, tap zones at the sides, the
/// floating cluster at the bottom.
pub fn presenting<'a>(app: &'a App, o: &'a Open) -> Element<'a, Message> {
    let key = o.key;
    let route = move |m: Msg| crate::split::route(key, sm(m));
    let slides = list(o, app.settings.slides_sides);
    let at = o.slides.as_ref().and_then(|s| slides.iter().position(|x| *x == s.sheet)).unwrap_or(0);
    let tablet = crate::mode() == crate::Mode::Tablet;
    // Wide zones with a mouse; with a pen only the edges (the pen writes on the slide).
    let zone_w = if tablet { Length::Fixed(64.0) } else { Length::FillPortion(15) };
    let zone = |m: Msg| -> Element<'a, Message> { mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill)).on_press(route(m)).into() };
    let zones = row![container(zone(Msg::Prev)).width(zone_w).height(Length::Fill), Space::new().width(if tablet { Length::Fill } else { Length::FillPortion(70) }), container(zone(Msg::Next)).width(zone_w).height(Length::Fill)];
    let round = |g: Glyph, on: bool, m: Option<Message>| ui::tool(g, on, m.is_some()).on_press_maybe(m);
    let mut cluster = row![
        round(Glyph::ArrowLeft, false, (at > 0).then(|| route(Msg::Prev))),
        container(text(format!("{} / {}", at + 1, slides.len().max(1))).font(theme::meta_font()).size(13).color(p().text)).padding([0, 8]),
        round(Glyph::ArrowRight, false, (at + 1 < slides.len()).then(|| route(Msg::Next))),
        ui::bar_divider(),
    ]
    .spacing(2)
    .align_y(Alignment::Center);
    if tablet {
        use crate::tablet::{Msg as T, Tool};
        let tool = app.tablet.tool;
        cluster = cluster.push(round(Glyph::Pen, tool == Tool::Pen, Some(Message::Tablet(T::Tool(Tool::Pen)))));
        cluster = cluster.push(round(Glyph::Laser, tool == Tool::Laser, Some(Message::Tablet(T::Tool(Tool::Laser)))));
        cluster = cluster.push(round(Glyph::Eraser, tool == Tool::Eraser, Some(Message::Tablet(T::Tool(Tool::Eraser)))));
    } else {
        let on = o.pages.own_laser.borrow().mouse;
        cluster = cluster.push(widgets_tip(round(Glyph::Laser, on, Some(route(Msg::Laser))), tr("Laserpointer (oder L halten)")));
    }
    cluster = cluster.push(ui::bar_divider());
    cluster = cluster.push(widgets_tip(round(Glyph::Restore, false, Some(route(Msg::Stop(true)))), tr("Präsentation beenden (Esc)")));
    let cluster = container(container(cluster).padding([6, 8]).style(ui::bar_style(24.0))).align_bottom(Length::Fill).center_x(Length::Fill).padding(Padding { bottom: 18.0, ..Padding::ZERO });
    stack![app.pane_view(o, true), zones, cluster].into()
}

fn widgets_tip<'a>(b: iced::widget::Button<'a, Message>, tip: &'a str) -> Element<'a, Message> {
    crate::widgets::tip(b, tip)
}

/// The zoom menu's part for slide mode: on (editing, presenting) or off, side pages as slides.
pub fn menu_items<'a>(app: &'a App, o: &'a Open) -> Vec<Element<'a, Message>> {
    let mut v = vec![ui::divider(), ui::section(tr("Folien"))];
    if o.slides.is_some() {
        v.push(ui::item(Glyph::Maximize, tr("Präsentieren"), None, sm(Msg::Start(true))));
        v.push(ui::item(Glyph::Close, tr("Folienmodus beenden"), None, sm(Msg::Stop(false))));
    } else {
        v.push(ui::item(Glyph::Page, tr("Folienmodus"), None, sm(Msg::Start(false))));
        v.push(ui::item(Glyph::Maximize, tr("Präsentieren"), None, sm(Msg::Start(true))));
    }
    let sides = app.settings.slides_sides;
    v.push(ui::item(Glyph::Right, tr("Seitenblätter als Folien"), Some(if sides { tr("AN") } else { tr("AUS") }), sm(Msg::Sides(!sides))));
    v
}

// --- what it does ------------------------------------------------------------------------------

impl App {
    pub(crate) fn on_slides(&mut self, m: Msg) -> Task<Message> {
        self.chrome.menu = None;
        let sides = self.settings.slides_sides;
        match m {
            Msg::Sides(on) => {
                self.settings.slides_sides = on;
                if self.persist_settings {
                    self.settings.save();
                }
                // The slide shown stays when it still is one; else the main page it belongs to.
                if let Some(o) = self.pane_mut()
                    && let Some(sl) = &o.slides
                {
                    let slides = list(o, on);
                    if !slides.contains(&sl.sheet) {
                        let main = o.pages.pages.iter().find(|p| p.placed.sheet_id == sl.sheet).map(|p| p.placed.main_node.clone());
                        if let Some(s) = main.and_then(|n| o.pages.pages.iter().find(|p| p.placed.node == n)).map(|p| p.placed.sheet_id.clone()) {
                            self.show_slide(&s);
                        }
                    }
                }
                Task::none()
            }
            Msg::Start(present) => {
                let Some(o) = self.pane_mut() else { return Task::none() };
                let slides = list(o, sides);
                let was = o.slides.clone();
                let Some(sheet) = was.as_ref().map(|s| s.sheet.clone()).or_else(|| slide_in_view(o, &slides)) else { return Task::none() };
                o.slides = Some(Slides { present, sheet: sheet.clone(), pull: (0.0, 0.0), pull_at: None });
                self.page_panel = false;
                self.show_slide(&sheet);
                if present && !was.is_some_and(|w| w.present) {
                    self.say(tr("Präsentation: Pfeiltasten oder Tippen links/rechts blättern, Esc beendet"));
                    return window_mode(iced::window::Mode::Fullscreen);
                }
                Task::none()
            }
            Msg::Stop(keep) => {
                let Some(o) = self.pane_mut() else { return Task::none() };
                let Some(sl) = o.slides.take() else { return Task::none() };
                {
                    let mut own = o.pages.own_laser.borrow_mut();
                    if own.mouse {
                        own.mouse = false;
                        own.lift(crate::pages::laser_now());
                    }
                }
                if keep {
                    o.slides = Some(Slides { present: false, ..sl.clone() });
                    self.show_slide(&sl.sheet);
                } else if o.pages.board.is_some()
                    && let Some(c) = o.pages.exit_board(o.camera)
                {
                    o.camera = c;
                }
                if sl.present { window_mode(iced::window::Mode::Windowed) } else { Task::none() }
            }
            Msg::Next | Msg::Prev | Msg::First | Msg::Last => {
                let Some(o) = self.pane() else { return Task::none() };
                let Some(sl) = &o.slides else { return Task::none() };
                let slides = list(o, sides);
                let at = slides.iter().position(|s| *s == sl.sheet).unwrap_or(0);
                let to = match m {
                    Msg::Next => (at + 1).min(slides.len().saturating_sub(1)),
                    Msg::Prev => at.saturating_sub(1),
                    Msg::First => 0,
                    _ => slides.len().saturating_sub(1),
                };
                if let Some(s) = slides.get(to).cloned()
                    && to != at
                {
                    self.show_slide(&s);
                }
                Task::none()
            }
            Msg::Laser => {
                if let Some(o) = self.pane() {
                    let mut own = o.pages.own_laser.borrow_mut();
                    own.mouse = !own.mouse;
                    if !own.mouse {
                        own.lift(crate::pages::laser_now());
                    }
                }
                Task::none()
            }
        }
    }

    /// Shows slide `sheet` in the active pane, fitted (where others look follows).
    fn show_slide(&mut self, sheet: &str) {
        let Some(o) = self.pane_mut() else { return };
        let Some(sl) = o.slides.as_mut() else { return };
        sl.sheet = sheet.to_string();
        sl.pull = (0.0, 0.0);
        let c = fit(o, sheet);
        let id = o.id.clone();
        o.camera = c;
        self.send_presence(&id);
    }

    /// Keys while the active pane shows slides: Bild↑/↓, the arrows and space turn, Pos1/Ende
    /// go to the first/last, Esc leaves presenting, then slide mode. None: not for slides.
    pub(crate) fn slide_key(&mut self, key: &iced::keyboard::Key) -> Option<Task<Message>> {
        use iced::keyboard::{Key, key::Named};
        let sl = self.pane()?.slides.as_ref()?;
        let present = sl.present;
        let m = match key.as_ref() {
            Key::Named(Named::PageDown | Named::ArrowRight | Named::ArrowDown | Named::Space) => Msg::Next,
            Key::Named(Named::PageUp | Named::ArrowLeft | Named::ArrowUp) => Msg::Prev,
            Key::Named(Named::Home) => Msg::First,
            Key::Named(Named::End) => Msg::Last,
            Key::Named(Named::Escape) => Msg::Stop(present),
            _ => return None,
        };
        Some(self.handle(sm(m)))
    }

    /// The slide shown changed size or the layout moved (folded, a page added): the slide is
    /// fitted again; a slide that is gone gives way to the nearest.
    pub(crate) fn slides_relayout(&mut self) {
        let sides = self.settings.slides_sides;
        let Screen::Notebook(s) = &mut self.screen else { return };
        for o in s.panes.iter_mut() {
            let Some(sl) = &o.slides else { continue };
            let slides = list(o, sides);
            if slides.contains(&sl.sheet) {
                continue;
            }
            match slide_in_view(o, &slides) {
                Some(next) => {
                    if let Some(sl) = o.slides.as_mut() {
                        sl.sheet = next.clone();
                    }
                    o.camera = fit(o, &next);
                }
                None => o.slides = None,
            }
        }
    }
}

/// The window full screen or back.
fn window_mode(mode: iced::window::Mode) -> Task<Message> {
    iced::window::latest().and_then(move |id| iced::window::set_mode(id, mode))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_pull_must_go_far_enough() {
        assert!(super::PULL > 0.1 && super::PULL < 0.5);
    }
}
