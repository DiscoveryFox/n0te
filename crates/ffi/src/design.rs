//! Designs for the Android app: the built-in ones, the imported ones in a folder, reading a
//! file or a pasted AI answer (with errors and warnings to show), storing it, and the prompt
//! that asks an AI for a design. The format and its rules live in `n0te_core::design`.

use std::path::Path;

use n0te_core::design::{self, Design};

use crate::{N0teError, R};

/// A decoration behind the library.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiDecor {
    /// "snow", "lights", "stars", "grid", "petals", "leaves", "scanlines" (more may come:
    /// skip kinds you don't know).
    pub kind: String,
    /// 0xRRGGBB; empty: the app's default colours for the kind.
    pub colors: Vec<u32>,
    /// 0 = a little … 1 = a lot.
    pub amount: f32,
    /// Moves over time.
    pub animated: bool,
}

/// How a design shows itself in the small square on its card (core `design::Preview`):
/// ground and accent (null: the design's own), a mark (may be empty), a pattern ("dots",
/// "grid", "lines", "stripes", "waves", "checks"; empty: none; skip ones you don't know).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPreview {
    pub background: Option<u32>,
    pub accent: Option<u32>,
    pub mark: String,
    pub pattern: String,
}

/// 1.0's look of a design beyond its colours (core `look::Look`). Every word below is an id the
/// core knows; skip ones you don't know and draw n0te's usual way.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiLook {
    /// "round", "square", "cut", "hand".
    pub corner: String,
    /// Outline width in dp (0 … 4).
    pub border: f32,
    /// "solid", "double", "dashed", "hand".
    pub line: String,
    /// "none", "soft", "hard" (hard: moved by shadow_dx/dy dp, in shadow_color).
    pub shadow: String,
    pub shadow_dx: f32,
    pub shadow_dy: f32,
    pub shadow_color: u32,
    /// Faces: "grotesk", "mono", "dot", "serif", "hand", "display", "fraktur", "pixel", "elegant", "terminal".
    pub font_body: String,
    pub font_heading: String,
    pub font_label: String,
    /// "keep", "upper", "lower".
    pub heading_case: String,
    pub label_case: String,
    /// All text larger or smaller (0.85 … 1.35).
    pub font_scale: f32,
    /// What the design calls things (keys of core `look::WORDS`), German and English.
    pub words_de: std::collections::HashMap<String, String>,
    pub words_en: std::collections::HashMap<String, String>,
    /// Icon stroke in dp at 24 (1 … 3.5); "line", "pixel", "hand".
    pub icon_stroke: f32,
    pub icon_style: String,
    /// Behind the library, settings and menu screens: "" (the plain background), "plain",
    /// "lines", "grid", "dots", "gradient", "wood", "paper", "blots", "scanlines".
    pub backdrop: String,
    /// The backdrop's colours (empty: from the design's colours) and its step in dp.
    pub backdrop_colors: Vec<u32>,
    pub backdrop_step: f32,
    /// "still", "calm", "normal", "playful" (the system's "reduce motion" always wins).
    pub motion: String,
    /// "none", "soft", "click", "retro", "paper" (only if the person turned sounds on).
    pub sounds: String,
    /// The tool bar: "pill", "box", "pencil_case", "paper", "blots"; labels "icons", "words", "both".
    pub bar_form: String,
    pub bar_labels: String,
    /// The pen's picture in Einstellungen › Stift: "dots", "plain", "pencil", "pixel", "brush".
    pub pen: String,
    /// Choices in the settings: "fields" (a field with ⌄) or "text" (the value with ›).
    pub choices: String,
    /// The library greets by the time of day instead of its title.
    pub greeting: bool,
    /// How see-through cards, menus and panels are over the backdrop (0 … 0.6).
    pub glass: f32,
}

impl From<&n0te_core::look::Look> for FfiLook {
    fn from(l: &n0te_core::look::Look) -> Self {
        use n0te_core::look::*;
        let (shadow, dx, dy, sc) = match l.shape.shadow {
            Shadow::None => ("none", 0.0, 0.0, 0),
            Shadow::Soft => ("soft", 0.0, 0.0, 0),
            Shadow::Hard { dx, dy, color } => ("hard", dx, dy, color),
        };
        let case = |c: Case| match c {
            Case::Keep => "keep",
            Case::Upper => "upper",
            Case::Lower => "lower",
        };
        FfiLook {
            corner: match l.shape.corner { Corner::Round => "round", Corner::Square => "square", Corner::Cut => "cut", Corner::Hand => "hand" }.into(),
            border: l.shape.border,
            line: match l.shape.line { Line::Solid => "solid", Line::Double => "double", Line::Dashed => "dashed", Line::Hand => "hand" }.into(),
            shadow: shadow.into(),
            shadow_dx: dx,
            shadow_dy: dy,
            shadow_color: sc,
            font_body: l.fonts.body.id().into(),
            font_heading: l.fonts.heading.id().into(),
            font_label: l.fonts.label.id().into(),
            heading_case: case(l.fonts.heading_case).into(),
            label_case: case(l.fonts.label_case).into(),
            font_scale: l.fonts.scale,
            words_de: l.words.de.clone().into_iter().collect(),
            words_en: l.words.en.clone().into_iter().collect(),
            icon_stroke: l.icons.stroke,
            icon_style: match l.icons.style { IconStyle::Line => "line", IconStyle::Pixel => "pixel", IconStyle::Hand => "hand" }.into(),
            backdrop: l.backdrop.as_ref().map(|b| b.kind.id().to_string()).unwrap_or_default(),
            backdrop_colors: l.backdrop.as_ref().map(|b| b.colors.clone()).unwrap_or_default(),
            backdrop_step: l.backdrop.as_ref().map(|b| b.step).unwrap_or(24.0),
            motion: match l.motion { Motion::Still => "still", Motion::Calm => "calm", Motion::Normal => "normal", Motion::Playful => "playful" }.into(),
            sounds: match l.sounds { Sounds::None => "none", Sounds::Soft => "soft", Sounds::Click => "click", Sounds::Retro => "retro", Sounds::Paper => "paper" }.into(),
            bar_form: match l.bar.form { BarForm::Pill => "pill", BarForm::Box => "box", BarForm::PencilCase => "pencil_case", BarForm::Paper => "paper", BarForm::Blots => "blots" }.into(),
            bar_labels: match l.bar.labels { BarLabels::Icons => "icons", BarLabels::Words => "words", BarLabels::Both => "both" }.into(),
            pen: match l.pen { PenPicture::Dots => "dots", PenPicture::Plain => "plain", PenPicture::Pencil => "pencil", PenPicture::Pixel => "pixel", PenPicture::Brush => "brush" }.into(),
            choices: match l.choices { Choices::Fields => "fields", Choices::Text => "text" }.into(),
            greeting: l.greeting,
            glass: l.glass,
        }
    }
}

/// The words a design may rename: (key, German, English) as n0te says them.
#[uniffi::export]
pub fn design_word_keys() -> Vec<Vec<String>> {
    n0te_core::look::WORDS.iter().map(|(k, de, en)| vec![k.to_string(), de.to_string(), en.to_string()]).collect()
}

/// A design. Colours are 0xRRGGBB.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiDesign {
    pub id: String,
    pub name: String,
    pub name_en: String,
    pub desc: String,
    pub desc_en: String,
    pub author: String,
    pub dark: bool,
    pub background: u32,
    pub surface: u32,
    pub surface2: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub paper: u32,
    /// Corner radii in dp.
    pub radius_button: f32,
    pub radius_card: f32,
    pub radius_panel: f32,
    /// "mono_caps", "sans", "serif".
    pub label: String,
    /// "dot", "mono", "sans", "serif".
    pub heading: String,
    /// "outline", "tonal", "rule".
    pub fill: String,
    pub shadows: bool,
    pub decor: Vec<FfiDecor>,
    /// How it shows itself on its card (null: draw a miniature from its colours).
    pub preview: Option<FfiPreview>,
    /// 1.0: shapes, faces, words, icons, backdrop, motion, sounds, bar, pen picture, choices.
    pub look: FfiLook,
    /// The same look for "Lesbarkeit zuerst": n0te's words and readable faces, shapes kept.
    pub plain_look: FfiLook,
    /// Ships with n0te: can't be deleted.
    pub builtin: bool,
    /// The design as a file, to share it.
    pub json: String,
}

impl From<&Design> for FfiDesign {
    fn from(d: &Design) -> Self {
        let c = d.colors;
        FfiDesign {
            id: d.id.clone(),
            name: d.name.clone(),
            name_en: d.name_en.clone(),
            desc: d.desc.clone(),
            desc_en: d.desc_en.clone(),
            author: d.author.clone(),
            dark: d.dark,
            background: c.background,
            surface: c.surface,
            surface2: c.surface_2,
            border: c.border,
            text: c.text,
            muted: c.muted,
            accent: c.accent,
            on_accent: c.on_accent,
            paper: c.paper,
            radius_button: d.radius[0],
            radius_card: d.radius[1],
            radius_panel: d.radius[2],
            label: d.label.id().into(),
            heading: d.heading.id().into(),
            fill: d.fill.id().into(),
            shadows: d.shadows,
            decor: d.decor.iter().map(|x| FfiDecor { kind: x.kind.id().into(), colors: x.colors.clone(), amount: x.amount, animated: x.kind.animated() }).collect(),
            preview: d.preview.as_ref().map(|p| FfiPreview { background: p.background, accent: p.accent, mark: p.mark.clone(), pattern: p.pattern.map(|x| x.id().to_string()).unwrap_or_default() }),
            look: FfiLook::from(&d.look),
            plain_look: FfiLook::from(&d.look.plain()),
            builtin: d.builtin,
            json: design::to_json(d),
        }
    }
}

/// What reading a design file found: the design (none if there are errors), the errors
/// (all of them, ready to hand back to the AI) and warnings about what was adjusted.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiDesignRead {
    pub design: Option<FfiDesign>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// The designs that ship with n0te, in picker order.
#[uniffi::export]
pub fn design_builtins() -> Vec<FfiDesign> {
    design::builtins().iter().map(FfiDesign::from).collect()
}

/// How many of [`design_builtins`] are the classics (the rest are the worlds, then the special ones).
#[uniffi::export]
pub fn design_classics() -> u32 {
    design::CLASSICS as u32
}

/// How many of [`design_builtins`] after the classics are the worlds ("Welten").
#[uniffi::export]
pub fn design_worlds() -> u32 {
    design::WORLDS as u32
}

/// The designs imported into `dir`, by name.
#[uniffi::export]
pub fn design_imported(dir: String) -> Vec<FfiDesign> {
    design::load_dir(Path::new(&dir)).iter().map(FfiDesign::from).collect()
}

/// Reads a design from a file's text or a whole pasted AI answer, without storing it.
#[uniffi::export]
pub fn design_read(text: String, english: bool) -> FfiDesignRead {
    match design::parse(&text) {
        Ok(p) => FfiDesignRead { design: Some(FfiDesign::from(&p.design)), errors: Vec::new(), warnings: p.warnings.iter().map(|w| w.text(english)).collect() },
        Err(e) => FfiDesignRead { design: None, errors: e.iter().map(|p| p.text(english)).collect(), warnings: Vec::new() },
    }
}

/// Reads and stores a design in `dir` (a design of the same name is replaced; another one
/// with the same id gets "-2"). Returns it as stored.
#[uniffi::export]
pub fn design_import(dir: String, text: String) -> R<FfiDesign> {
    let dir = Path::new(&dir);
    let mut d = design::parse(&text).map_err(|e| N0teError::Failed { msg: e.iter().map(|p| p.text(false)).collect::<Vec<_>>().join("\n") })?.design;
    d.id = design::free_id(&d, &design::load_dir(dir));
    design::save(dir, &d).map_err(|e| N0teError::Failed { msg: e.to_string() })?;
    Ok(FfiDesign::from(&d))
}

/// Deletes an imported design; false if it couldn't be.
#[uniffi::export]
pub fn design_remove(dir: String, id: String) -> bool {
    design::remove(Path::new(&dir), &id).is_ok()
}

/// The instructions to paste into an AI chat, with the format and an example.
#[uniffi::export]
pub fn design_prompt(english: bool) -> String {
    design::ai_prompt(english)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn designs_cross_the_bridge_whole() {
        let all = design_builtins();
        assert!(all.len() >= 14 && all[0].id == "nothing" && all.iter().all(|d| d.builtin));
        assert_eq!(design_classics(), 6);
        let xmas = all.iter().find(|d| d.id == "christmas").unwrap();
        assert!(xmas.decor.iter().any(|d| d.kind == "snow" && d.animated));
        assert_eq!(design_read(xmas.json.clone(), false).design.unwrap().id, "my-christmas");

        let dir = std::env::temp_dir().join(format!("n0te-ffi-designs-{}", std::process::id()));
        let dir_s = dir.to_string_lossy().to_string();
        let r = design_read("{ \"name\": \"X\" }".into(), true);
        assert!(r.design.is_none() && r.errors.iter().any(|e| e.starts_with("colors")));
        assert!(design_import(dir_s.clone(), "nope".into()).is_err());
        let mine = r##"{"name":"Mint","colors":{"background":"#0b1512","surface":"#11201b","text":"#e8f5ef","accent":"#2dd4a0"}}"##;
        let a = design_import(dir_s.clone(), mine.into()).unwrap();
        let again = design_import(dir_s.clone(), mine.into()).unwrap();
        assert_eq!((a.id.as_str(), again.id.as_str()), ("mint", "mint"), "the same design is replaced");
        let other = design_import(dir_s.clone(), mine.replace("\"Mint\"", "\"Mint\",\"id\":\"mint\",\"author\":\"x\"").replace("Mint", "Minze")).unwrap();
        assert_eq!(other.id, "mint-2");
        assert_eq!(design_imported(dir_s.clone()).len(), 2);
        assert!(design_remove(dir_s.clone(), "mint".into()));
        assert!(!design_remove(dir_s.clone(), "../x".into()));
        assert_eq!(design_imported(dir_s.clone()).len(), 1);
        assert!(design_prompt(false).contains("Mein Wunsch"));
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// The names of n0te's line icons (core `glyphs`): the app checks its own `Glyph` against them,
/// so the desktop draws the same icons.
#[uniffi::export]
pub fn glyph_names() -> Vec<String> {
    n0te_core::glyphs::Glyph::ALL.iter().map(|g| g.name()).collect()
}
