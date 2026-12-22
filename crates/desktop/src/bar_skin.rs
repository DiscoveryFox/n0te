//! The bar's look in ONE place (1.0, pkg L): its frame and each button's face, as n0te draws them
//! (a floating pill, round buttons filled with the text colour when picked). The notebook's bar
//! and the bar editor draw only through [`bar_skin`]; a design's own bar form (core
//! `look::BarForm`) is here: a box with the design's edges, a stitched leather pencil case with
//! the pens standing in it, a newspaper's section line with words between rules, blots of paint.
//!
//! The hook: `pub fn bar_skin() -> BarSkin`, read once per frame (the design may change any time).
//! `BarSkin::framed(container, upright, floating)` puts the bar's frame around it,
//! `BarSkin::face(picked, hovered, size)` is a button's face (its icon tint from
//! `BarSkin::tint`), `BarSkin::art` what a form draws in place of or behind the icon,
//! `BarSkin::word` the word it shows instead, `BarSkin::divider(upright)` the line between
//! groups, `BarSkin::grip()` the dots to take the bar by.

use iced::widget::canvas::{self, Frame as Canvas, Path, Stroke};
use iced::widget::{Container, Space, container, stack};
use iced::{Background, Border, Color, Element, Length, Point, Rectangle, Renderer, Shadow, Theme, Vector, mouse};
use n0te_core::look::{BarForm, BarLabels};

use crate::looks::{self, Role};
use crate::theme::{self, alpha, p, s};

/// How the bar looks in the design in use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarSkin {
    /// The design's bar form.
    pub form: BarForm,
    /// Words under or instead of the icons.
    pub labels: BarLabels,
    /// The frame's corner (px).
    pub radius: f32,
    /// A button's size at "M" (px; S and L scale it).
    pub tool: f32,
    /// Between two buttons (px).
    pub gap: f32,
    /// Inside the frame: along it and across (px).
    pub pad: (f32, f32),
}

/// The bar's look for the design in use.
pub fn bar_skin() -> BarSkin {
    let bar = theme::look().bar;
    let (gap, pad) = match bar.form {
        BarForm::Pill => (2.0, (8.0, 6.0)),
        BarForm::Box => (3.0, (8.0, 6.0)),
        BarForm::PencilCase => (4.0, (14.0, 9.0)),
        BarForm::Paper => (8.0, (10.0, 7.0)),
        BarForm::Blots => (9.0, (6.0, 4.0)),
    };
    BarSkin { form: bar.form, labels: bar.labels, radius: 24.0, tool: 38.0, gap, pad }
}

impl BarSkin {
    /// The frame (a floating one throws a soft shadow) as a container's style.
    pub fn frame(&self, _upright: bool, floating: bool) -> impl Fn(&Theme) -> container::Style + use<> {
        let (form, radius) = (self.form, self.radius);
        move |_| {
            let l = if s().fill == theme::Fill::Rule { alpha(p().text, 0.4) } else { p().border };
            let show = crate::ui::line().a > 0.0;
            let soft = if floating { Shadow { color: alpha(Color::BLACK, 0.35), offset: Vector::new(0.0, 8.0), blur_radius: 24.0 } } else { Shadow::default() };
            let (background, line, width, corner, shadow) = match form {
                BarForm::Pill => (Some(p().surface), l, if show { 1.0 } else { 0.0 }, s().panel.min(radius), soft),
                BarForm::Box => (Some(p().surface), p().border, theme::line_w().max(1.0), s().panel.min(4.0), theme::float_shadow(soft)),
                BarForm::PencilCase => (Some(leather()), mix(leather(), Color::BLACK, 0.3), 1.0, 16.0, Shadow { color: alpha(Color::BLACK, 0.35), offset: Vector::new(0.0, 4.0), blur_radius: 12.0 }),
                // (The rules are drawn over it: `framed`.)
                BarForm::Paper => (Some(p().chrome), Color::TRANSPARENT, 0.0, 0.0, soft),
                // (Blots lie on the page themselves; lying over it, on a wash that keeps the
                // colours and widths readable.)
                BarForm::Blots => (floating.then(|| alpha(p().surface, 0.92)), Color::TRANSPARENT, 0.0, radius, Shadow::default()),
            };
            container::Style {
                background: background.map(Background::Color),
                text_color: Some(p().text),
                border: Border { color: if width > 0.0 { line } else { Color::TRANSPARENT }, width, radius: corner.into() },
                shadow,
                ..Default::default()
            }
        }
    }

    /// `content` (the bar's row or column, padded) in its frame.
    pub fn framed<'a, M: 'a>(&self, content: Container<'a, M>, upright: bool, floating: bool) -> Element<'a, M> {
        // A hand-drawn, cut or double box: the design's own frame around it.
        if self.form == BarForm::Box && looks::framed() {
            return looks::frame(Role::Panel, "bar", content);
        }
        let content = content.style(self.frame(upright, floating));
        match self.form {
            BarForm::PencilCase => stack![content, over(Trim::Stitches)].into(),
            BarForm::Paper => stack![content, over(Trim::Rules { upright })].into(),
            _ => content.into(),
        }
    }

    /// A button's icon colour.
    pub fn tint(&self, picked: bool, enabled: bool) -> Color {
        let (on, off) = match self.form {
            BarForm::Box => (p().on_accent, p().text),
            BarForm::PencilCase => (leather(), p().surface),
            // (White on every paint.)
            BarForm::Blots => (Color::WHITE, Color::WHITE),
            BarForm::Pill | BarForm::Paper => (p().chrome, p().text),
        };
        if picked {
            on
        } else if enabled {
            off
        } else if self.form == BarForm::Blots {
            alpha(off, 0.45)
        } else if self.form == BarForm::PencilCase {
            alpha(off, 0.4)
        } else {
            alpha(p().muted, 0.5)
        }
    }

    /// A button's face `size` px (filled when picked; lit while the pointer is over it).
    pub fn face(&self, picked: bool, hovered: bool, size: f32) -> container::Style {
        let (fill, lit, corner) = match self.form {
            BarForm::Pill => (p().text, Some(0.08), size / 2.0),
            BarForm::Box => (p().accent, Some(0.12), s().button.min(8.0)),
            BarForm::PencilCase => (p().surface, Some(0.12), 9.0),
            BarForm::Paper => (p().text, Some(0.1), 0.0),
            // (The blot says it: `art` paints the picked one bigger.)
            BarForm::Blots => (Color::TRANSPARENT, None, size / 2.0),
        };
        let background = if picked && fill.a > 0.0 {
            Some(Background::Color(fill))
        } else {
            lit.filter(|_| hovered).map(|k| Background::Color(self.shade(k)))
        };
        container::Style { background, border: Border { radius: corner.into(), ..Default::default() }, text_color: Some(self.tint(picked, true)), ..Default::default() }
    }

    /// A share `k` of the bar's icon colour over what the bar is made of, as one solid colour
    /// (see-through it would come out far brighter than on Android: the GPU mixes in linear light).
    pub fn shade(&self, k: f32) -> Color {
        let under = match self.form {
            BarForm::PencilCase => leather(),
            BarForm::Paper => p().chrome,
            _ => p().surface,
        };
        mix(under, self.bare(), k)
    }

    /// The word a button shows instead of its icon (a newspaper's section line): for the tools,
    /// lying bars only; `own`: the name the person gave the button or the kind's.
    pub fn word(&self, kind: &str, own: &str, upright: bool) -> Option<String> {
        const WORDY: [&str; 9] = ["pen", "marker", "tape", "eraser", "select", "text", "add", "laser", "present"];
        if self.labels != BarLabels::Words || upright || !WORDY.contains(&kind) {
            return None;
        }
        let en = crate::i18n::lang() == crate::i18n::Lang::En;
        let words = &theme::look().words;
        let designed = if en { words.en.get(kind) } else { words.de.get(kind) };
        Some(designed.cloned().unwrap_or_else(|| own.to_string()))
    }

    /// How wide a button saying `word` is (px).
    pub fn word_width(word: &str) -> f32 {
        word.chars().count() as f32 * 7.6 + 16.0
    }

    /// Whether every button also says its name under the icon.
    pub fn names(&self) -> bool {
        self.labels == BarLabels::Both
    }

    /// What the form draws around a button's `icon` in a `w` × `h` box: the blot of paint behind
    /// it (the `index`th paint), or in a pencil case the pencil standing for a pen (`ink`), the
    /// picked one further out (`out`: the way from the bar to the page).
    pub fn art<'a, M: 'a>(&self, icon: Element<'a, M>, seed: &str, index: usize, ink: Option<Color>, picked: bool, w: f32, h: f32, out: Vector) -> Element<'a, M> {
        let drawn = |art: Art| -> Element<'a, M> { canvas::Canvas::new(art).width(w).height(h).into() };
        match (self.form, ink) {
            (BarForm::Blots, _) => stack![drawn(Art::Blot { seed: n0te_core::chrome::seed_of(seed), index: index as u32, picked }), container(icon).center_x(w).center_y(h)].into(),
            (BarForm::PencilCase, Some(ink)) => drawn(Art::Pencil { ink, picked, out }),
            _ => container(icon).center_x(w).center_y(h).into(),
        }
    }

    /// Colours, widths, favourites, the title and the text tools: on the leather of a pencil
    /// case they lie on a slip of paper, so they read as everywhere.
    pub fn tray<'a, M: 'a>(&self, content: Element<'a, M>) -> Element<'a, M> {
        if self.form != BarForm::PencilCase {
            return content;
        }
        container(content).padding(TRAY).style(|_: &Theme| container::Style { background: Some(p().surface.into()), border: Border { radius: 9.0.into(), ..Default::default() }, text_color: Some(p().text), ..Default::default() }).into()
    }

    /// An icon that lies on the bar itself, not on a button's face or paint.
    pub fn bare(&self) -> Color {
        if self.form == BarForm::Blots { p().text } else { self.tint(false, true) }
    }

    /// Words beside the buttons (a label under one).
    pub fn muted(&self) -> Color {
        if self.form == BarForm::PencilCase { alpha(p().surface, 0.85) } else { p().muted }
    }

    /// Whether a pen is drawn as a pencil here.
    pub fn pencils(&self) -> bool {
        self.form == BarForm::PencilCase
    }

    /// The line between groups.
    pub fn divider<'a, M: 'a>(&self, upright: bool) -> Element<'a, M> {
        let form = self.form;
        let line = container(Space::new()).style(move |_: &Theme| {
            let c = match form {
                BarForm::PencilCase => alpha(p().surface, 0.35),
                BarForm::Paper => p().text,
                BarForm::Blots => Color::TRANSPARENT,
                _ => p().border,
            };
            container::Style { background: Some(c.into()), ..Default::default() }
        });
        if upright { container(line.width(22).height(1)).padding([6, 0]).into() } else { container(line.width(1).height(22)).padding([0, 6]).into() }
    }

    /// The colour of the grip's dots.
    pub fn grip(&self) -> Color {
        if self.form == BarForm::PencilCase { p().surface } else { p().muted }
    }
}

/// `a` with `k` of `b` in it.
fn mix(a: Color, b: Color, k: f32) -> Color {
    let at = |a: f32, b: f32| a + (b - a) * k;
    Color { r: at(a.r, b.r), g: at(a.g, b.g), b: at(a.b, b.b), a: a.a }
}

/// Around what lies on a slip of paper in a pencil case (px).
pub const TRAY: f32 = 4.0;

/// The pencil case's leather: the design's text colour warmed with its accent.
fn leather() -> Color {
    mix(p().text, p().accent, 0.18)
}

/// What is drawn over a frame.
#[derive(Debug, Clone, Copy)]
enum Trim {
    /// The pencil case's seam, a dashed line along the edge.
    Stitches,
    /// The newspaper's rules along the bar's two sides.
    Rules { upright: bool },
}

fn over<'a, M: 'a>(t: Trim) -> Element<'a, M> {
    canvas::Canvas::new(t).width(Length::Fill).height(Length::Fill).into()
}

impl<M> canvas::Program<M> for Trim {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = Canvas::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        match *self {
            Trim::Stitches => {
                let seam = Path::new(|b| b.rounded_rectangle(Point::new(4.5, 4.5), iced::Size::new((w - 9.0).max(0.0), (h - 9.0).max(0.0)), 11.0.into()));
                f.stroke(&seam, Stroke { line_dash: canvas::LineDash { segments: &[6.0, 4.0], offset: 0 }, ..Stroke::default().with_color(alpha(p().surface, 0.6)).with_width(1.2) });
            }
            Trim::Rules { upright } => {
                for at in [0.5, 3.5] {
                    for far in [false, true] {
                        let (a, b) = if upright {
                            let x = if far { w - at } else { at };
                            (Point::new(x, 0.0), Point::new(x, h))
                        } else {
                            let y = if far { h - at } else { at };
                            (Point::new(0.0, y), Point::new(w, y))
                        };
                        // (A heavy and a fine rule above, one below: a newspaper's head.)
                        if !far || at < 1.0 {
                            f.stroke(&Path::line(a, b), Stroke::default().with_color(p().text).with_width(1.0));
                        }
                    }
                }
            }
        }
        vec![f.into_geometry()]
    }
}

/// A button's drawing.
#[derive(Debug, Clone, Copy)]
enum Art {
    Blot { seed: u32, index: u32, picked: bool },
    Pencil { ink: Color, picked: bool, out: Vector },
}

fn shape(pts: &[[f32; 2]]) -> Path {
    Path::new(|b| {
        for (i, p) in pts.iter().enumerate() {
            let at = Point::new(p[0], p[1]);
            if i == 0 { b.move_to(at) } else { b.line_to(at) }
        }
        b.close();
    })
}

impl<M> canvas::Program<M> for Art {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = Canvas::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        match *self {
            Art::Blot { seed, index, picked } => {
                let k = if picked { 1.0 } else { 0.86 };
                let c = p().accent;
                let rgb = ((c.r * 255.0) as u32) << 16 | ((c.g * 255.0) as u32) << 8 | (c.b * 255.0) as u32;
                let paint = theme::rgb_of(n0te_core::chrome::blot_colour(rgb, index));
                f.translate(Vector::new(w * (1.0 - k) / 2.0, h * (1.0 - k) / 2.0));
                f.fill(&shape(&n0te_core::chrome::blot(w * k, h * k, seed)), paint);
                // (The paint pools lighter where the brush lifted.)
                f.fill(&shape(&n0te_core::chrome::blot(w * k * 0.5, h * k * 0.4, seed ^ 0x55)), alpha(Color::WHITE, 0.14));
                if picked {
                    f.stroke(&shape(&n0te_core::chrome::blot(w, h, seed)), Stroke::default().with_color(p().text).with_width(1.5));
                }
            }
            Art::Pencil { ink, picked, out } => {
                // Drawn point down, then turned the way out of the bar.
                let turn = (-out.x).atan2(out.y);
                let len = if picked { h } else { h * 0.82 };
                f.translate(Vector::new(w / 2.0, h / 2.0));
                f.rotate(turn);
                f.translate(Vector::new(-w / 2.0, -h / 2.0));
                let pts = n0te_core::chrome::pencil(w, len);
                f.fill(&shape(&pts[..4]), ink);
                // (An ink as dark as the leather keeps its edge.)
                f.stroke(&shape(&pts[..4]), Stroke::default().with_color(alpha(p().surface, 0.55)).with_width(1.0));
                f.fill(&shape(&pts[4..7]), mix(p().surface, leather(), 0.15));
                f.fill(&shape(&pts[7..]), ink);
            }
        }
        vec![f.into_geometry()]
    }
}
