//! How things from the web look on a page (pkg2 Q, as on the tablet): a link card (core
//! `linkcard`: the site, the title, a line or two of the page's description, its picture left
//! or on top; a click opens the link) and the small line under a picture or a quote from the
//! web ("Titel · host · 15.12.2026"; a click opens the page). Both are drawn over the canvas
//! like text boxes, at the page's zoom.

use std::path::{Path, PathBuf};

use iced::widget::{Space, column, container, image, mouse_area, row, text};
use iced::{Border, Color, Element, Length, Padding, Shadow, Vector};
use n0te_core::linkcard::{self, LEADING};
use n0te_core::sheet::Card;
use n0te_core::websource::Source;

use crate::app::Message;
use crate::theme;

thread_local! {
    /// Card pictures read once per file and shape (blobs have no file ending to go by: from the
    /// bytes), cut to the shape of their place (an image drawn to cover its place isn't cut off
    /// at its edges everywhere, and its corners must follow the card's).
    static PICTURES: std::cell::RefCell<std::collections::HashMap<(PathBuf, i32), image::Handle>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// The picture at `path` cut to `aspect` (width / height) about its middle.
fn picture(path: &Path, aspect: f32) -> Option<image::Handle> {
    let key = (path.to_path_buf(), (aspect * 100.0).round() as i32);
    PICTURES.with(|m| {
        let mut m = m.borrow_mut();
        if let Some(h) = m.get(&key) {
            return Some(h.clone());
        }
        let img = ::image::load_from_memory(&std::fs::read(path).ok()?).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 || !aspect.is_finite() || aspect <= 0.0 {
            return None;
        }
        let (cw, ch) = if w as f32 / h as f32 > aspect { (((h as f32 * aspect).round() as u32).clamp(1, w), h) } else { (w, ((w as f32 / aspect).round() as u32).clamp(1, h)) };
        let part = ::image::imageops::crop_imm(&img, (w - cw) / 2, (h - ch) / 2, cw, ch).to_image();
        let handle = image::Handle::from_rgba(cw, ch, part.into_raw());
        m.insert(key, handle.clone());
        Some(handle)
    })
}

fn open(url: &str) -> Message {
    Message::OpenLink(crate::pages::LinkHit::Uri(url.to_string()))
}

/// The card's edge and its fill (paper stays light in every design: a white card with a soft
/// grey edge and a faint shadow).
const EDGE: Color = Color::from_rgb(0.80, 0.81, 0.84);

/// A link card at zoom `z` (screen px per page point); `file`: its picture's file once here.
pub fn card<'a>(c: &Card, file: Option<&Path>, z: f32) -> Element<'a, Message> {
    let l = c.layout();
    let t = l.text;
    let k = c.size / linkcard::SIZE;
    let line = |s: f32| iced::widget::text::LineHeight::Absolute((s * LEADING * z).into());
    let title = linkcard::fit(&c.info.shown_title(), t.width(), l.title_size, linkcard::TITLE_LINES);
    let desc = linkcard::fit(&c.info.description, t.width(), l.desc_size, linkcard::DESC_LINES);
    let mut words = column![text(linkcard::fit(&c.info.site, t.width(), l.site_size, 1)).size(l.site_size * z).line_height(line(l.site_size)).font(theme::SANS_MEDIUM).color(theme::PAPER_MUTED)].spacing(3.0 * k * z);
    words = words.push(text(title).size(l.title_size * z).line_height(line(l.title_size)).font(theme::SANS_BOLD).color(theme::INK));
    if !desc.is_empty() {
        words = words.push(text(desc).size(l.desc_size * z).line_height(line(l.desc_size)).font(theme::SANS).color(theme::PAPER_MUTED));
    }
    let words = container(words).width(Length::Fixed(t.width() * z)).height(Length::Fixed(t.height() * z)).clip(true);
    let r = l.radius * z;
    let body: Element<'a, Message> = match l.pic {
        Some(p) => {
            let wide = p.y1 >= l.h - 0.5;
            let radius = if wide { iced::border::Radius { top_left: r, bottom_left: r, top_right: 0.0, bottom_right: 0.0 } } else { iced::border::Radius { top_left: r, top_right: r, bottom_left: 0.0, bottom_right: 0.0 } };
            let pic: Element<'a, Message> = match file.and_then(|f| picture(f, p.width() / p.height().max(1.0))) {
                Some(h) => image(h).content_fit(iced::ContentFit::Fill).width(Length::Fixed(p.width() * z)).height(Length::Fixed(p.height() * z)).border_radius(radius).into(),
                // Not here yet (it syncs): a quiet tint in its place.
                None => container(Space::new()).width(Length::Fixed(p.width() * z)).height(Length::Fixed(p.height() * z)).style(move |_| container::Style { background: Some(theme::PAPER_TINT.into()), border: Border { radius, ..Default::default() }, ..Default::default() }).into(),
            };
            if wide {
                row![pic, container(words).padding(Padding { top: t.y0 * z, left: (t.x0 - p.x1) * z, right: 0.0, bottom: 0.0 })].into()
            } else {
                column![pic, container(words).padding(Padding { top: (t.y0 - p.y1) * z, left: t.x0 * z, right: 0.0, bottom: 0.0 })].into()
            }
        }
        None => container(words).padding(Padding { top: t.y0 * z, left: t.x0 * z, right: 0.0, bottom: 0.0 }).into(),
    };
    let card = container(body).width(Length::Fixed(l.w * z)).height(Length::Fixed(l.h * z)).clip(true).style(move |_| container::Style {
        background: Some(Color::WHITE.into()),
        border: Border { color: EDGE, width: 1.0, radius: r.into() },
        shadow: Shadow { color: Color { a: 0.10, ..Color::BLACK }, offset: Vector::new(0.0, 1.5 * z.min(2.0)), blur_radius: 4.0 * z.min(2.0) },
        ..Default::default()
    });
    let area = mouse_area(card).on_press(open(&c.info.url)).interaction(iced::mouse::Interaction::Pointer);
    // A right click: selected (n0te Tablet) or the hold menu, as on the page.
    crate::widgets::pointer(area).on_right(|at| Message::Chrome(crate::editor::Msg::Hold(at))).hold_by_touch(false).into()
}

/// The line under a picture or a quote from the web, `w` screen px wide at zoom `z`.
pub fn source_line<'a>(s: &Source, w: f32, z: f32) -> Element<'a, Message> {
    let size = n0te_core::sheet::SOURCE_SIZE * z;
    let words = text(s.line()).size(size).font(theme::SANS).color(theme::PAPER_MUTED).wrapping(iced::widget::text::Wrapping::None);
    let line = container(words).width(Length::Fixed(w.max(40.0))).clip(true);
    mouse_area(line).on_press(open(&s.url)).interaction(iced::mouse::Interaction::Pointer).into()
}
