//! A turned text box on the page (core `turn`: text turns about its top-left corner). iced lays
//! text out upright only, so a turned box is drawn on a canvas, its lines turned (as paths);
//! the Markdown shows as plain lines here (headings bold). Typing into it shows it upright.

use iced::widget::canvas::{self, Canvas};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse};
use n0te_core::sheet::TextBox;

use crate::theme;

/// The canvas showing `tb` turned, `zoom` px per page point, covering `size` px; `pivot` is
/// where the box's top-left corner lands in it.
struct Turned {
    lines: Vec<(String, bool)>,
    size: f32,
    width: f32,
    angle: f32,
    pivot: Point,
}

impl<M> canvas::Program<M> for Turned {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.translate(iced::Vector::new(self.pivot.x, self.pivot.y));
        frame.rotate(self.angle);
        let mut y = 0.0;
        for (line, bold) in &self.lines {
            let size = if *bold { self.size * 1.25 } else { self.size };
            frame.fill_text(canvas::Text {
                content: line.clone(),
                position: Point::new(0.0, y),
                max_width: self.width,
                color: theme::INK,
                size: size.into(),
                font: if *bold { theme::SANS_BOLD } else { theme::SANS },
                ..canvas::Text::default()
            });
            // Long lines wrap: as many rows as the text is wide (about half a size per letter).
            let rows = ((line.chars().count() as f32 * size * 0.5) / self.width.max(1.0)).ceil().max(1.0);
            y += rows * size * 1.4;
        }
        vec![frame.into_geometry()]
    }
}

/// The Markdown of a box as plain lines: list marks and emphasis left out, headings marked bold.
pub fn plain_lines(md: &str) -> Vec<(String, bool)> {
    md.lines()
        .map(|l| {
            let t = l.trim_start();
            let heading = t.starts_with('#');
            let t = t.trim_start_matches('#').trim_start();
            let t = if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) { format!("• {rest}") } else { t.to_string() };
            (t.replace("**", "").replace("__", "").replace('`', ""), heading)
        })
        .collect()
}

/// `tb` turned on a page at `zoom`: the canvas (sized to the box around it) and where its
/// top-left corner goes relative to the box's own top-left corner (px).
pub fn view<'a, M: 'a>(tb: &TextBox, zoom: f32) -> (Element<'a, M>, (f32, f32)) {
    let h = tb.height();
    let r = tb.turned(h).bounds();
    let (x0, y0) = ((r.x0 - tb.x) * zoom, (r.y0 - tb.y) * zoom);
    let size = Size::new((r.width() * zoom).max(1.0), (r.height() * zoom).max(1.0));
    let program = Turned { lines: plain_lines(&tb.text), size: tb.size * zoom, width: tb.w * zoom, angle: tb.angle, pivot: Point::new(-x0, -y0) };
    (Canvas::new(program).width(Length::Fixed(size.width)).height(Length::Fixed(size.height)).into(), (x0, y0))
}

#[cfg(test)]
mod tests {
    #[test]
    fn markdown_reads_as_plain_lines() {
        let l = super::plain_lines("# Titel\n- **fett** Punkt\nText `code`");
        assert_eq!(l, vec![("Titel".into(), true), ("• fett Punkt".into(), false), ("Text code".into(), false)]);
    }
}
