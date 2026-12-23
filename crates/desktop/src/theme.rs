//! The designs (the same as on the tablet, from `n0te_core::design`), each a palette *and* a
//! style — corner radii, how buttons are filled (outlined, tonal, hairline), the voice of labels
//! (mono caps, sans, serif) and the heading face (dot matrix, mono, sans, serif) — plus
//! decorations (decor.rs). People import their own. Every colour, font and control style the UI
//! uses comes from here.

use iced::widget::{button, container, scrollable, slider, text, text_editor, text_input, toggler};
use iced::{Background, Border, Color, Font, Shadow, Theme, Vector, color, font};

// --- designs ---------------------------------------------------------------------------------

pub use n0te_core::design::{Fill, Heading, Label};
use n0te_core::design::{Decor, Design};

/// A design's shapes and voice.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    /// Corner radii of buttons, cards and dialogs.
    pub button: f32,
    pub card: f32,
    pub panel: f32,
    pub label: Label,
    pub heading: Heading,
    pub fill: Fill,
    /// Soft shadows under cards and dialogs.
    pub lift: bool,
}

/// 1.0: everything a design says beyond its colours (core `look`).
pub use n0te_core::look::{self as looks, Look};

/// A design for the chrome (and the paper's tint on screen; exports stay white): colours,
/// style and decorations. The built-in ones are the core's (`crates/core/designs`, the same as
/// the tablet's); imported ones are read from [`designs_dir`].
#[derive(Debug, Clone)]
pub struct Palette {
    pub id: String,
    pub name: String,
    pub name_en: String,
    pub desc: String,
    pub desc_en: String,
    pub author: String,
    pub chrome: Color,
    pub surface: Color,
    pub surface_2: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    /// Text and icons on the accent.
    pub on_accent: Color,
    pub paper: Color,
    pub dark: bool,
    pub style: Style,
    pub decor: Vec<Decor>,
    /// How it shows itself in the square on its card (None: a miniature from its colours).
    pub preview: Option<n0te_core::design::Preview>,
    /// Ships with n0te (imported ones can be copied out and deleted).
    pub builtin: bool,
    /// The design as a file.
    pub json: String,
    /// Shapes, faces, words, icons, backdrop, motion, sounds, bar, pen picture, choices.
    pub look: Look,
    /// The same with n0te's words and readable faces ("Lesbarkeit zuerst").
    pub plain: Look,
}

impl Palette {
    /// The name in the app's language.
    pub fn title(&self) -> &str {
        if crate::i18n::lang() == crate::i18n::Lang::En && !self.name_en.is_empty() { &self.name_en } else { &self.name }
    }

    /// What it looks like, in the app's language.
    pub fn about(&self) -> &str {
        if crate::i18n::lang() == crate::i18n::Lang::En && !self.desc_en.is_empty() { &self.desc_en } else { &self.desc }
    }
}

fn rgb(v: u32) -> Color {
    Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// A core colour (0xRRGGBB) for iced.
pub fn rgb_of(v: u32) -> Color {
    rgb(v)
}

/// A design as a palette that lives as long as the program (designs are few and small; one
/// re-imported under the same id simply leaks its old copy).
fn leak(d: &Design) -> &'static Palette {
    let c = d.colors;
    Box::leak(Box::new(Palette {
        id: d.id.clone(),
        name: d.name.clone(),
        name_en: d.name_en.clone(),
        desc: d.desc.clone(),
        desc_en: d.desc_en.clone(),
        author: d.author.clone(),
        chrome: rgb(c.background),
        surface: rgb(c.surface),
        surface_2: rgb(c.surface_2),
        border: rgb(c.border),
        text: rgb(c.text),
        muted: rgb(c.muted),
        accent: rgb(c.accent),
        on_accent: rgb(c.on_accent),
        paper: rgb(c.paper),
        dark: d.dark,
        style: {
            // Square corners: the radii go; every other corner keeps the design's radii (hand-drawn and cut ones are drawn with them).
            let k = if d.look.shape.corner == looks::Corner::Square { 0.0 } else { 1.0 };
            Style { button: d.radius[0] * k, card: d.radius[1] * k, panel: d.radius[2] * k, label: d.label, heading: d.heading, fill: d.fill, lift: d.shadows || d.look.shape.shadow != looks::Shadow::None }
        },
        decor: d.decor.clone(),
        preview: d.preview.clone(),
        builtin: d.builtin,
        json: n0te_core::design::to_json(d),
        look: d.look.clone(),
        plain: d.look.plain(),
    }))
}

/// "Lesbarkeit zuerst" (Einstellungen › Design): n0te's words and readable faces in every design.
static PLAIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_plain(on: bool) {
    PLAIN.store(on, std::sync::atomic::Ordering::Relaxed);
    body_face_follows();
}

/// The body face all running text is set in follows the design (looks::apply_body_face), when
/// it changes.
fn body_face_follows() {
    static LAST: std::sync::Mutex<Option<looks::Font>> = std::sync::Mutex::new(None);
    let body = look().fonts.body;
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last != Some(body) {
        *last = Some(body);
        crate::looks::apply_body_face();
    }
}

pub fn plain() -> bool {
    PLAIN.load(std::sync::atomic::Ordering::Relaxed)
}

/// The current design's look (its plain form with "Lesbarkeit zuerst").
pub fn look() -> &'static Look {
    if plain() { &p().plain } else { &p().look }
}

/// What the current design calls `key` (a key of core `look::WORDS`) in the app's language.
pub fn word(key: &str) -> String {
    look().word(key, crate::i18n::lang() == crate::i18n::Lang::En).to_string()
}

static BUILTIN: std::sync::LazyLock<Vec<&'static Palette>> = std::sync::LazyLock::new(|| n0te_core::design::builtins().iter().map(leak).collect());
static IMPORTED: std::sync::RwLock<Vec<&'static Palette>> = std::sync::RwLock::new(Vec::new());
/// The current design: always a leaked [`Palette`] (or null before the first switch).
static CURRENT: std::sync::atomic::AtomicPtr<Palette> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// The designs that ship with n0te, in picker order (the classics first, see [`classics`]).
pub fn builtins() -> &'static [&'static Palette] {
    &BUILTIN
}

/// How many of [`builtins`] are the classics; the rest are the special ones.
pub fn classics() -> usize {
    n0te_core::design::CLASSICS
}

/// The imported designs, by name.
pub fn imported() -> Vec<&'static Palette> {
    IMPORTED.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Every design: built-in, then imported.
pub fn all() -> Vec<&'static Palette> {
    builtins().iter().copied().chain(imported()).collect()
}

/// Where imported designs live: `<config>/designs`.
pub fn designs_dir() -> std::path::PathBuf {
    #[cfg(test)]
    crate::settings::keep_apart();
    n0te_platform::paths::config_dir().join("designs")
}

/// Reads the imported designs from `dir` (at start and after an import or delete). The
/// current design stays as it is until the next [`set_theme`].
pub fn load_imported(dir: &std::path::Path) {
    let list: Vec<&'static Palette> = n0te_core::design::load_dir(dir).iter().map(leak).collect();
    *IMPORTED.write().unwrap_or_else(|e| e.into_inner()) = list;
}

/// A palette for a design that isn't stored (yet): the import preview.
pub fn preview(d: &Design) -> &'static Palette {
    leak(d)
}

/// The current theme.
pub fn p() -> &'static Palette {
    let ptr = CURRENT.load(std::sync::atomic::Ordering::Acquire);
    if ptr.is_null() {
        return BUILTIN[0];
    }
    // SAFETY: CURRENT only ever holds pointers made from `&'static Palette`s (leaked boxes that
    // are never freed), see `set_theme`.
    unsafe { &*ptr }
}

/// The current design's shapes and voice.
pub fn s() -> &'static Style {
    &p().style
}

/// Switches the theme (unknown ids: Nothing).
pub fn set_theme(id: &str) {
    let t: &'static Palette = all().into_iter().find(|t| t.id == id).unwrap_or(BUILTIN[0]);
    show(t);
}

/// Shows `t` (a palette made with [`preview`]: the Werkstatt's copy while it is worked on).
pub fn show(t: &'static Palette) {
    CURRENT.store(t as *const Palette as *mut Palette, std::sync::atomic::Ordering::Release);
    body_face_follows();
}
pub const INK: Color = color!(0x111114);
pub const PAPER_MUTED: Color = color!(0x8A8A92);
pub const PAPER_RULE: Color = color!(0xE4E4E8);
pub const PAPER_TINT: Color = color!(0xF5F5F7);
/// Page background patterns.
pub const PATTERN: Color = color!(0xD3D6DE);
pub const PATTERN_DOT: Color = color!(0xB4B7C0);

// --- fonts -----------------------------------------------------------------------------------

/// Static instances only: cosmic-text 0.15 (iced 0.14) registers a variable font at its
/// default-instance weight and refuses other weights of that family (it then falls back to a
/// system font), so every weight we use must exist as its own face.
pub const FONT_DATA: [&[u8]; 16] = [
    include_bytes!("../fonts/SpaceGrotesk-Regular.ttf"),
    include_bytes!("../fonts/SpaceGrotesk-Medium.ttf"),
    include_bytes!("../fonts/SpaceGrotesk-Bold.ttf"),
    include_bytes!("../fonts/SpaceMono-Regular.ttf"),
    include_bytes!("../fonts/SpaceMono-Bold.ttf"),
    include_bytes!("../fonts/Doto.ttf"),
    include_bytes!("../fonts/NotoSerif-Regular.ttf"),
    include_bytes!("../fonts/NotoSerif-Medium.ttf"),
    // 1.0's design faces (core look::Font).
    include_bytes!("../fonts/PatrickHand-Regular.ttf"),
    include_bytes!("../fonts/PlayfairDisplay-Regular.ttf"),
    include_bytes!("../fonts/PlayfairDisplay-Italic.ttf"),
    include_bytes!("../fonts/UnifrakturCook-Bold.ttf"),
    include_bytes!("../fonts/Silkscreen-Regular.ttf"),
    include_bytes!("../fonts/Silkscreen-Bold.ttf"),
    include_bytes!("../fonts/CormorantGaramond-SemiBold.ttf"),
    include_bytes!("../fonts/VT323-Regular.ttf"),
];

/// The app's default face: the generic sans serif, which follows the design's body face
/// (looks::apply_body_face; Space Grotesk in n0te's own designs). Text on the page never uses it.
pub const BODY_FACE: Font = Font::DEFAULT;
/// Body text.
pub const SANS: Font = Font::with_name("Space Grotesk");
pub const SANS_MEDIUM: Font = Font { weight: font::Weight::Medium, ..SANS };
pub const SANS_BOLD: Font = Font { weight: font::Weight::Bold, ..SANS };
/// Chrome labels, numbers, code.
pub const MONO: Font = Font::with_name("Space Mono");
pub const MONO_BOLD: Font = Font { weight: font::Weight::Bold, ..MONO };
/// Dot-matrix display face (wordmark). Variable font: only its default weight (Black) matches.
pub const DOT: Font = Font { weight: font::Weight::Black, ..Font::with_name("Doto") };
/// Serif (Sepia's labels, Sepia's and Wald's headings).
pub const SERIF: Font = Font::with_name("Noto Serif");
pub const SERIF_MEDIUM: Font = Font { weight: font::Weight::Medium, ..SERIF };
/// 1.0's design faces: handwriting, a newspaper's serif (and its italic), blackletter, pixels,
/// an old fine serif, an old terminal. Variable Playfair: its default instance (Regular) only.
pub const HAND: Font = Font::with_name("Patrick Hand");
pub const DISPLAY: Font = Font::with_name("Playfair Display");
pub const DISPLAY_ITALIC: Font = Font { style: font::Style::Italic, ..DISPLAY };
pub const FRAKTUR: Font = Font { weight: font::Weight::Bold, ..Font::with_name("UnifrakturCook") };
pub const PIXEL: Font = Font::with_name("Silkscreen");
pub const PIXEL_BOLD: Font = Font { weight: font::Weight::Bold, ..PIXEL };
pub const ELEGANT: Font = Font { weight: font::Weight::Semibold, ..Font::with_name("Cormorant Garamond") };
pub const TERMINAL: Font = Font::with_name("VT323");

/// A design face (core `look::Font`), bold where it has a bold or medium cut.
pub fn face(f: looks::Font, strong: bool) -> Font {
    use looks::Font as F;
    match (f, strong) {
        (F::Grotesk, false) => SANS,
        (F::Grotesk, true) => SANS_MEDIUM,
        (F::Mono, false) => MONO,
        (F::Mono, true) => MONO_BOLD,
        (F::Dot, _) => DOT,
        (F::Serif, false) => SERIF,
        (F::Serif, true) => SERIF_MEDIUM,
        (F::Hand, _) => HAND,
        (F::Display, _) => DISPLAY,
        (F::Fraktur, _) => FRAKTUR,
        (F::Pixel, false) => PIXEL,
        (F::Pixel, true) => PIXEL_BOLD,
        (F::Elegant, _) => ELEGANT,
        (F::Terminal, _) => TERMINAL,
    }
}

/// How large a face reads next to Space Grotesk at the same size (labels and headings are
/// scaled by it so that every design's text has about the same presence).
fn optical(f: looks::Font) -> f32 {
    use looks::Font as F;
    match f {
        F::Grotesk | F::Display => 1.0,
        F::Mono => 0.86,
        F::Dot => 1.3,
        F::Serif => 1.04,
        F::Hand => 1.15,
        F::Fraktur => 1.12,
        F::Pixel => 0.8,
        F::Elegant => 1.2,
        F::Terminal => 1.3,
    }
}

fn in_case(text: &str, c: looks::Case) -> String {
    match c {
        looks::Case::Keep => text.to_string(),
        looks::Case::Upper => text.to_uppercase(),
        looks::Case::Lower => text.to_lowercase(),
    }
}

/// `size` for text in face `f`, as large as Space Grotesk reads at `size` and as the design
/// scales its text (1.0 Einstellungen' rows).
pub fn sized(f: looks::Font, size: f32) -> f32 {
    size * optical(f).min(1.15) * look().fonts.scale
}

/// Label sizes (logical px).
pub const LABEL: f32 = 11.0;
pub const SMALL: f32 = 12.0;
pub const BODY: f32 = 16.0;

// --- voice -----------------------------------------------------------------------------------

/// A label in the design's case: mono designs shout ("PDF IMPORTIEREN"), the others don't.
pub fn cased(label: &str) -> String {
    in_case(label, look().fonts.label_case)
}

/// Mono caps labels: small and wide (they shout).
fn shouting() -> bool {
    let f = look().fonts;
    f.label == looks::Font::Mono && f.label_case == looks::Case::Upper
}

pub fn label_font() -> Font {
    face(look().fonts.label, true)
}

pub fn label_size() -> f32 {
    // The tablet's sizes (Voice.labelSize in Styled.kt): mono caps 12, Space Grotesk 14, serif 14.5.
    let f = look().fonts;
    let base = if shouting() { 12.0 } else if f.label == looks::Font::Serif { 14.5 } else { 14.0 * optical(f.label).min(1.15) };
    base * f.scale
}

/// A button label: write it in sentence case ("PDF importieren"), the design picks the case.
pub fn btn<'a>(label: &str) -> text::Text<'a> {
    text(cased(label)).font(label_font()).size(label_size())
}

/// A compact button label (row actions).
pub fn btn_small<'a>(label: &str) -> text::Text<'a> {
    text(cased(label)).font(label_font()).size(label_size() - 1.5)
}

/// Button padding: mono labels are small and wide, the others want more air.
pub fn pad() -> iced::Padding {
    if shouting() { [10.0, 16.0].into() } else { [10.0, 18.0].into() }
}

/// Small facts (page counts, ages, paths).
pub fn meta_font() -> Font {
    face(look().fonts.label, false)
}

/// Titles of things (notebook cards, options).
pub fn title_font() -> Font {
    let f = look().fonts;
    if f.heading == looks::Font::Serif { SERIF_MEDIUM } else { face(f.body, true) }
}

/// A small label above a group ("NOTIZBÜCHER" / "Notizbücher").
pub fn caption<'a>(label: &str) -> text::Text<'a> {
    let f = look().fonts;
    let t = if shouting() {
        text(label.to_uppercase()).font(MONO).size(11.0 * f.scale)
    } else if f.label == looks::Font::Serif {
        text(in_case(label, f.label_case)).font(SERIF).size(14.0 * f.scale)
    } else {
        text(in_case(label, f.label_case)).font(face(f.label, true)).size(13.0 * optical(f.label).min(1.15) * f.scale)
    };
    t.color(p().muted)
}

/// A heading in the design's display face (screen titles, dialog titles).
pub fn heading<'a>(label: &str, size: f32) -> text::Text<'a> {
    let f = look().fonts;
    let (font, k) = match f.heading {
        looks::Font::Mono => (MONO_BOLD, 0.8),
        looks::Font::Grotesk => (SANS_BOLD, 1.0),
        looks::Font::Serif => (SERIF_MEDIUM, 1.05),
        other => (face(other, true), optical(other)),
    };
    text(in_case(label, f.heading_case)).font(font).size(size * k * f.scale).color(p().text)
}

/// The secondary surface of tonal designs: a tint of the accent on dark, a grey on light.
fn tonal() -> Color {
    if p().dark { alpha(p().accent, 0.16) } else { p().surface_2 }
}

/// A box's corners in the design: hand-drawn corners each a little different (`seed`: which
/// kind of box), cut ones a little round where iced draws them (looks::frame cuts them).
pub fn corners(r: f32, seed: u32) -> iced::border::Radius {
    match look().shape.corner {
        looks::Corner::Hand => {
            let [a, b, c, d] = n0te_core::chrome::corner_radii(looks::Corner::Hand, r, seed);
            iced::border::Radius { top_left: a, top_right: b, bottom_right: c, bottom_left: d }
        }
        looks::Corner::Cut => (r * 0.35).into(),
        _ => r.into(),
    }
}

/// How thick outlines are (the design's border; n0te's designs: 1 where they draw lines).
pub fn line_w() -> f32 {
    look().shape.border
}

/// [`glassy`] on the design's own ground, for what floats over something (dialogs, menus): the dimmed
/// screen or the library's words under it would show through.
pub fn grounded(c: Color) -> Color {
    mix(p().chrome, glassy(c))
}

/// A surface colour as see-through as the design wants it (`look.glass`).
pub fn glassy(c: Color) -> Color {
    Color { a: c.a * (1.0 - look().glass), ..c }
}

/// The shadow under menus and dialogs: the design's hard one, else the soft one where it has
/// shadows.
pub fn float_shadow(soft: Shadow) -> Shadow {
    if let looks::Shadow::Hard { dx, dy, color } = look().shape.shadow {
        return Shadow { color: rgb(color), offset: Vector::new(dx, dy), blur_radius: 0.0 };
    }
    if s().lift { soft } else { Shadow::default() }
}

fn lift(strength: f32) -> Shadow {
    if let looks::Shadow::Hard { dx, dy, color } = look().shape.shadow {
        return Shadow { color: rgb(color), offset: Vector::new(dx, dy), blur_radius: 0.0 };
    }
    // (Behind something see-through it would show as a grey rim inside.)
    if s().lift && look().glass <= 0.0 {
        Shadow { color: Color { a: ((if p().dark { 0.30 } else { 0.08 }) * strength).min(0.8), ..Color::BLACK }, offset: Vector::new(0.0, 2.0 * strength), blur_radius: 10.0 * strength }
    } else {
        Shadow::default()
    }
}

pub fn theme() -> Theme {
    let t = p();
    Theme::custom(t.name.clone(), iced::theme::Palette { background: t.chrome, text: t.text, primary: t.accent, success: color!(0x3DDC84), warning: color!(0xF5B400), danger: t.accent })
}

fn border(c: Color, width: f32, radius: f32) -> Border {
    Border { color: c, width, radius: radius.into() }
}

pub fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

// --- containers ------------------------------------------------------------------------------

pub fn chrome(_: &Theme) -> container::Style {
    container::Style { background: Some(p().chrome.into()), text_color: Some(p().text), ..Default::default() }
}

/// The ground of the library and the settings: see-through where the design has a backdrop
/// (looks::grounded draws it under them), else [`chrome`].
pub fn ground(t: &Theme) -> container::Style {
    if look().backdrop.is_some() { bare(t) } else { chrome(t) }
}

pub fn surface(_: &Theme) -> container::Style {
    container::Style { background: Some(p().surface.into()), text_color: Some(p().text), ..Default::default() }
}

/// A 1 px hairline (used as a divider between chrome areas).
pub fn hairline(_: &Theme) -> container::Style {
    container::Style { background: Some(p().border.into()), ..Default::default() }
}

pub fn paper(_: &Theme) -> container::Style {
    container::Style {
        background: Some(p().paper.into()),
        text_color: Some(INK),
        border: border(p().border, 1.0, 2.0),
        // No blur shadow: invisible on black anyway, and tiny-skia rasterises the blur for the
        // whole (very tall) page on every frame.
        ..Default::default()
    }
}

pub fn code_box(_: &Theme) -> container::Style {
    container::Style { background: Some(PAPER_TINT.into()), border: border(PAPER_RULE, 1.0, 3.0), ..Default::default() }
}

pub fn formula_box(_: &Theme) -> container::Style {
    container::Style { background: Some(Color::WHITE.into()), border: border(alpha(p().accent, 0.35), 1.0, 3.0), ..Default::default() }
}

/// A small pill (status chips in the chrome).
pub fn chip(_: &Theme) -> container::Style {
    let line = match s().fill {
        Fill::Tonal => Color::TRANSPARENT,
        Fill::Rule => alpha(p().text, 0.3),
        Fill::Outline => p().border,
    };
    container::Style {
        background: Some((if s().fill == Fill::Tonal { tonal() } else { p().surface }).into()),
        text_color: Some(p().muted),
        border: border(line, if line.a > 0.0 { 1.0 } else { 0.0 }, s().button.min(12.0)),
        ..Default::default()
    }
}

// --- buttons ---------------------------------------------------------------------------------

fn is_hover(status: button::Status) -> bool {
    matches!(status, button::Status::Hovered | button::Status::Pressed)
}

/// A toggle button (choices): the chosen one is filled with the text colour, the others are
/// secondary buttons (Android's Choice).
pub fn tab(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    crate::ui::btn_style(if active { crate::ui::Kind::Selected } else { crate::ui::Kind::Secondary })
}

/// A secondary action (next to the primary one).
pub fn secondary(t: &Theme, status: button::Status) -> button::Style {
    crate::ui::btn_style(crate::ui::Kind::Secondary)(t, status)
}

/// A row in the outline sidebar.
pub fn row(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: (selected || hovered).then(|| Background::Color(if selected { p().surface_2 } else { p().surface })),
            text_color: if selected { p().text } else { alpha(p().text, 0.82) },
            border: border(Color::TRANSPARENT, 0.0, 4.0),
            ..Default::default()
        }
    }
}

/// A row in the library's sidebar: like an outline row, framed in the accent while a dragged
/// card is over it (letting go drops it there).
pub fn drop_row(selected: bool, over: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t, status| {
        let mut st = row(selected)(t, status);
        if over {
            st.background = Some(Background::Color(alpha(p().accent, 0.14)));
            st.border = border(p().accent, 1.5, 4.0);
            st.text_color = p().text;
        }
        st
    }
}

/// A card in "Auswählen": the ticked ones carry the accent.
pub fn card_ticked(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t, status| {
        let mut st = card(t, status);
        if on {
            st.border = Border { color: p().accent, width: 2.0, radius: corners(s().card, 4) };
        }
        st
    }
}

/// A menu's card (Android's dropdowns): see `ui::menu_style`.
pub fn menu(t: &Theme) -> container::Style {
    crate::ui::menu_style(t)
}

/// A row in a menu: the whole width lights up under the pointer; `danger` in the accent.
pub fn menu_row(danger: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    crate::ui::item_style(danger)
}

/// A notebook card in the library (cardBox): the surface, framed or lifted as the design wants;
/// a little lighter under the pointer.
pub fn card(_: &Theme, status: button::Status) -> button::Style {
    let hovered = is_hover(status);
    // Shapes iced can't draw: looks::frame draws the card, the button only holds it.
    if crate::looks::framed() {
        return button::Style { text_color: p().text, ..Default::default() };
    }
    let r = corners(s().card, 4);
    let tint = |c: Color| if hovered { mix(glassy(c), alpha(p().text, if p().dark { 0.06 } else { 0.04 })) } else { glassy(c) };
    match s().fill {
        Fill::Outline => button::Style { background: Some(Background::Color(tint(p().surface))), text_color: p().text, border: Border { color: p().border, width: line_w(), radius: r }, shadow: lift(1.0), ..Default::default() },
        Fill::Tonal => button::Style { background: Some(Background::Color(tint(p().surface))), text_color: p().text, border: Border { radius: r, ..Border::default() }, shadow: lift(1.0), ..Default::default() },
        Fill::Rule => button::Style {
            background: hovered.then(|| Background::Color(self::tint(0.05))),
            text_color: p().text,
            border: Border { color: alpha(p().text, 0.22), width: line_w(), radius: r },
            ..Default::default()
        },
    }
}

/// The tint a pointer adds: the text colour at `a` over the design's surface, solid. (See-through
/// it would be far brighter than on Android: the GPU mixes in linear light.)
pub fn tint(a: f32) -> Color {
    mix(p().surface, alpha(p().text, a))
}

/// `top` (with its alpha) over `base`.
fn mix(base: Color, top: Color) -> Color {
    let a = top.a;
    Color { r: base.r * (1.0 - a) + top.r * a, g: base.g * (1.0 - a) + top.g * a, b: base.b * (1.0 - a) + top.b * a, a: base.a.max(a) }
}

/// The primary action (the accent); its label faded while it can't be pressed.
pub fn accent_button(t: &Theme, status: button::Status) -> button::Style {
    crate::ui::btn_style(crate::ui::Kind::Primary)(t, status)
}

/// A dialog or floating card (panel() in Styled.kt): the surface (the raised surface in dark
/// tonal designs), the design's panel radius, a hairline where the design has lines, a soft
/// shadow where it has shadows.
pub fn panel(_: &Theme) -> container::Style {
    let bg = if s().fill == Fill::Tonal && p().dark { p().surface_2 } else { p().surface };
    let line = match s().fill {
        Fill::Outline => p().border,
        Fill::Tonal => Color::TRANSPARENT,
        Fill::Rule => alpha(p().text, 0.4),
    };
    container::Style {
        background: Some(grounded(bg).into()),
        text_color: Some(p().text),
        border: Border { color: line, width: if line.a > 0.0 { line_w() } else { 0.0 }, radius: corners(s().panel, 3) },
        shadow: float_shadow(Shadow { color: Color { a: if p().dark { 0.40 } else { 0.16 }, ..Color::BLACK }, offset: Vector::new(0.0, 6.0), blur_radius: 30.0 }),
        ..Default::default()
    }
}

/// [`panel`] without its box, for content that looks::frame draws the box around.
pub fn bare(_: &Theme) -> container::Style {
    container::Style { text_color: Some(p().text), ..Default::default() }
}

/// A group inside a screen (a settings section): rounded up to 18 px.
pub fn group(_: &Theme) -> container::Style {
    let r = corners(s().card.min(18.0), 5);
    match s().fill {
        Fill::Tonal => container::Style { background: Some(glassy(p().surface).into()), border: Border { radius: r, ..Border::default() }, shadow: lift(0.5), ..Default::default() },
        Fill::Outline => container::Style { background: Some(glassy(p().surface).into()), border: Border { color: p().border, width: line_w(), radius: r }, shadow: lift(0.5), ..Default::default() },
        Fill::Rule => container::Style { border: Border { color: alpha(p().text, 0.22), width: line_w(), radius: r }, ..Default::default() },
    }
}

/// A selectable option tile (export scope, design): the chosen one carries the accent.
pub fn option(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = is_hover(status);
        let base = if s().fill == Fill::Tonal { tonal() } else { p().surface };
        let line = if on { p().accent } else if s().fill == Fill::Tonal { Color::TRANSPARENT } else if s().fill == Fill::Rule { alpha(p().text, 0.3) } else { p().border };
        button::Style {
            background: Some(Background::Color(if hovered { mix(base, alpha(p().text, 0.05)) } else { base })),
            text_color: p().text,
            border: border(line, if on { 2.0 } else if line.a > 0.0 { 1.0 } else { 0.0 }, s().card.min(16.0)),
            ..Default::default()
        }
    }
}

/// A quiet action (close, cancel): no frame, muted (Android's QUIET).
pub fn ghost(t: &Theme, status: button::Status) -> button::Style {
    crate::ui::btn_style(crate::ui::Kind::Quiet)(t, status)
}

/// Text that opens something ("Alle › Uni"): quiet, plain on hover, no frame.
pub fn link(_: &Theme, status: button::Status) -> button::Style {
    button::Style { text_color: if is_hover(status) { p().text } else { p().muted }, ..Default::default() }
}

/// Text fields in the chrome.
pub fn field(_: &Theme, status: text_input::Status) -> text_input::Style {
    // As on the tablet: the frame stays, the red cursor shows where you type.
    let _ = status;
    let line = if s().fill == Fill::Rule { alpha(p().text, 0.35) } else { p().border };
    text_input::Style {
        background: Background::Color(if s().fill == Fill::Tonal { tonal() } else { p().chrome }),
        border: border(if s().fill == Fill::Tonal { Color::TRANSPARENT } else { line }, 1.0, s().button.min(12.0)),
        icon: p().muted,
        placeholder: p().muted,
        value: p().text,
        selection: alpha(p().accent, 0.3),
    }
}

/// The track of a switch that is off and the rest of a slider's: a quiet tint, never the border
/// colour (some designs draw their lines as bright as their text: off looked on).
pub fn off_track() -> Color {
    let hex = |c: Color| {
        let [r, g, b, _] = c.into_rgba8();
        (r as u32) << 16 | (g as u32) << 8 | b as u32
    };
    rgb(n0te_core::design::off_track(hex(p().surface), hex(p().text), hex(p().accent), hex(p().muted), p().dark, look().glass > 0.0))
}

/// A switch's track and knob; `mono` designs have a light track with the accent's knob. Where the
/// text is as good as the accent (Terminal's green) that knob is the ground's colour: it couldn't
/// be seen on its track.
pub fn switch_colours(mono: bool, on: bool) -> (Color, Color) {
    let (a, t) = (p().accent, p().text);
    let hex = |c: Color| {
        let [r, g, b, _] = c.into_rgba8();
        (r as u32) << 16 | (g as u32) << 8 | b as u32
    };
    let same = n0te_core::design::contrast(hex(a), hex(t)) < 1.5;
    match (mono, on) {
        (true, true) => (t, if same { p().chrome } else { a }),
        (true, false) => (p().chrome, p().muted),
        (false, true) => (a, p().on_accent),
        (false, false) => (off_track(), if p().dark { p().muted } else { Color::WHITE }),
    }
}

/// On/off switches: a pill (or a square in OLED) with the accent when on.
pub fn switch(_: &Theme, status: toggler::Status) -> toggler::Style {
    let on = matches!(status, toggler::Status::Active { is_toggled: true } | toggler::Status::Hovered { is_toggled: true } | toggler::Status::Disabled { is_toggled: true });
    let square = s().fill == Fill::Rule;
    let (track, knob) = switch_colours(s().label == Label::MonoCaps, on);
    toggler::Style {
        background: Background::Color(track),
        background_border_width: 1.0,
        background_border_color: if on { track } else if square { alpha(p().text, 0.5) } else { p().border },
        foreground: Background::Color(knob),
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
        text_color: Some(p().text),
        border_radius: square.then(|| 0.0.into()),
        padding_ratio: 0.18,
    }
}

/// Sliders: the accent rail, a round (or square) knob.
pub fn slider_style(_: &Theme, _status: slider::Status) -> slider::Style {
    // N0Slider: a 4 px track, the filled part and an 18 px knob in the accent (square in OLED).
    let square = s().fill == Fill::Rule;
    let shape = if square { slider::HandleShape::Rectangle { width: 18, border_radius: 0.0.into() } } else { slider::HandleShape::Circle { radius: 9.0 } };
    slider::Style {
        rail: slider::Rail { backgrounds: (p().accent.into(), off_track().into()), width: 4.0, border: border(Color::TRANSPARENT, 0.0, if square { 0.0 } else { 2.0 }) },
        handle: slider::Handle { shape, background: p().accent.into(), border_width: 0.0, border_color: Color::TRANSPARENT },
    }
}

// --- scrollables -----------------------------------------------------------------------------

/// A thin scroll bar at the right edge, as on Android.
pub fn thin() -> scrollable::Direction {
    scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4).margin(2))
}

/// [`thin`]'s look: it shows only while the pointer is over the column.
pub fn scroll_thin(t: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut st = scroll_dark(t, status);
    if matches!(status, scrollable::Status::Active { .. }) {
        st.vertical_rail.scroller.background = Color::TRANSPARENT.into();
    }
    st
}

pub fn scroll_dark(_: &Theme, status: scrollable::Status) -> scrollable::Style {
    let active = matches!(status, scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. });
    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller { background: Background::Color(if active { p().muted } else { tint(0.2) }), border: border(Color::TRANSPARENT, 0.0, 2.0) },
    };
    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
        auto_scroll: scrollable::AutoScroll {
            background: Background::Color(p().surface_2),
            border: border(p().border, 1.0, 8.0),
            shadow: Shadow::default(),
            icon: p().text,
        },
    }
}

// --- text editors on paper -------------------------------------------------------------------

pub fn editor_on_paper(_: &Theme, _status: text_editor::Status) -> text_editor::Style {
    text_editor::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        placeholder: color!(0xB0B0B8),
        value: INK,
        // Drawn over the glyphs, so it must stay translucent.
        selection: alpha(p().accent, 0.20),
    }
}

/// The text box editor: a thin red frame on the paper.
pub fn editor_on_paper_framed(_: &Theme, _status: text_editor::Status) -> text_editor::Style {
    text_editor::Style {
        background: Background::Color(Color { a: 0.92, ..Color::WHITE }),
        border: border(alpha(p().accent, 0.7), 1.0, 4.0),
        placeholder: color!(0xB0B0B8),
        value: INK,
        selection: alpha(p().accent, 0.20),
    }
}

/// Small buttons in the text box toolbar.
pub fn text_tool(_: &Theme, status: button::Status) -> button::Style {
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(if hovered { p().accent } else { Color::WHITE })),
        text_color: if hovered { p().on_accent } else { p().accent },
        border: border(p().accent, 1.0, 6.0),
        ..Default::default()
    }
}

/// Dims the screen under an overlay (palette, help, settings).
pub fn scrim(_: &Theme) -> container::Style {
    container::Style { background: Some(Color { a: 0.45, ..Color::BLACK }.into()), ..Default::default() }
}
