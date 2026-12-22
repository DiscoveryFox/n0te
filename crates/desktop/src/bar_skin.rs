//! The bar's look in ONE place (1.0, pkg L): its frame and each button's face, as n0te draws them
//! (a floating pill, round buttons filled with the text colour when picked). The notebook's bar
//! and the bar editor draw only through [`bar_skin`]; a design's own bar form (a pencil case, a
//! newspaper line, blots, a box: core `look::BarForm`) is a change of [`bar_skin`] alone.
//!
//! The hook: `pub fn bar_skin() -> BarSkin`, read once per frame (the design may change any time).
//! `BarSkin::frame(upright, floating)` styles the bar's frame, `BarSkin::face(picked, enabled,
//! size)` a button's round face (its icon tint from `BarSkin::tint`), `BarSkin::divider(upright)`
//! the line between groups, `BarSkin::grip()` the dots to take the bar by.

use iced::widget::{Space, container};
use iced::{Background, Border, Color, Element, Shadow, Theme, Vector};
use n0te_core::look::BarForm;

use crate::theme::{self, alpha, p, s};

/// How the bar looks in the design in use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarSkin {
    /// The design's bar form (today every form is drawn as n0te's pill).
    pub form: BarForm,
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
    BarSkin { form: theme::look().bar.form, radius: 24.0, tool: 38.0, gap: 2.0, pad: (8.0, 6.0) }
}

impl BarSkin {
    /// The frame (a floating one throws a soft shadow).
    pub fn frame(&self, _upright: bool, floating: bool) -> impl Fn(&Theme) -> container::Style + use<> {
        let radius = self.radius;
        move |_| {
            let l = if s().fill == theme::Fill::Rule { alpha(p().text, 0.4) } else { p().border };
            let show = crate::ui::line().a > 0.0;
            container::Style {
                background: Some(p().surface.into()),
                text_color: Some(p().text),
                border: Border { color: if show { l } else { Color::TRANSPARENT }, width: if show { 1.0 } else { 0.0 }, radius: s().panel.min(radius).into() },
                shadow: if floating { Shadow { color: alpha(Color::BLACK, 0.35), offset: Vector::new(0.0, 8.0), blur_radius: 24.0 } } else { Shadow::default() },
                ..Default::default()
            }
        }
    }

    /// A button's icon colour.
    pub fn tint(&self, picked: bool, enabled: bool) -> Color {
        if picked {
            p().chrome
        } else if enabled {
            p().text
        } else {
            alpha(p().muted, 0.5)
        }
    }

    /// A button's round face `size` px (filled with the text colour when picked; lit while the
    /// pointer is over it).
    pub fn face(&self, picked: bool, hovered: bool, size: f32) -> container::Style {
        container::Style {
            background: if picked {
                Some(Background::Color(p().text))
            } else if hovered {
                Some(Background::Color(alpha(p().text, 0.08)))
            } else {
                None
            },
            border: Border { radius: (size / 2.0).into(), ..Default::default() },
            text_color: Some(if picked { p().chrome } else { p().text }),
            ..Default::default()
        }
    }

    /// The line between groups.
    pub fn divider<'a, M: 'a>(&self, upright: bool) -> Element<'a, M> {
        let line = container(Space::new()).style(|_: &Theme| container::Style { background: Some(p().border.into()), ..Default::default() });
        if upright { container(line.width(22).height(1)).padding([6, 0]).into() } else { container(line.width(1).height(22)).padding([0, 6]).into() }
    }

    /// The colour of the grip's dots.
    pub fn grip(&self) -> Color {
        p().muted
    }
}
