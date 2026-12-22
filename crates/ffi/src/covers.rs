//! The library's covers, papers and the new notebook's drags (1.0, core `cover`, `paper`,
//! `format`): the same rules as n0te Laptop/Tablet.

/// A cover read from a notebook: its kind ("plain", "initial", "stripes", "dots", "page") and
/// its colour's id.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiCover {
    pub kind: String,
    pub colour: String,
}

/// A cover colour: id, name, the colour and what is drawn on it (0xRRGGBB).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiCoverColour {
    pub id: String,
    pub name: String,
    pub rgb: u32,
    pub ink: u32,
}

/// A cover kind: id and name ("Einfarbig", …).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiCoverKind {
    pub id: String,
    pub name: String,
}

/// A paper of the new notebook's strip: id, name ("Kästchen 5"), ruling and spacing in mm (0:
/// the spacing kept for that ruling).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPaperPreset {
    pub id: String,
    pub name: String,
    pub background: crate::FfiBackground,
    pub mm: f32,
}

/// What a notebook's stored cover means.
#[uniffi::export]
pub fn cover_parse(stored: String) -> FfiCover {
    let c = n0te_core::cover::parse(&stored);
    FfiCover { kind: c.kind.id().into(), colour: c.colour.into() }
}

/// The word to store for a cover of `kind` in `colour`.
#[uniffi::export]
pub fn cover_compose(kind: String, colour: String) -> String {
    let k = n0te_core::cover::Kind::from_id(&kind).unwrap_or(n0te_core::cover::Kind::Page);
    n0te_core::cover::compose(k, &colour)
}

/// A cover in a few words ("Blau", "Streifen · Grün", "Bild").
#[uniffi::export]
pub fn cover_describe(stored: String) -> String {
    n0te_core::cover::describe(&stored)
}

/// The cover colours, in their order.
#[uniffi::export]
pub fn cover_colours() -> Vec<FfiCoverColour> {
    n0te_core::cover::COLOURS.iter().map(|c| FfiCoverColour { id: c.id.into(), name: c.name.into(), rgb: c.rgb, ink: c.ink }).collect()
}

/// The cover kinds, in their order.
#[uniffi::export]
pub fn cover_kinds() -> Vec<FfiCoverKind> {
    n0te_core::cover::Kind::ALL.iter().map(|k| FfiCoverKind { id: k.id().into(), name: k.name().into() }).collect()
}

/// The new notebook's papers at a glance.
#[uniffi::export]
pub fn paper_presets() -> Vec<FfiPaperPreset> {
    n0te_core::paper::PRESETS.iter().map(|p| FfiPaperPreset { id: p.id.into(), name: p.name.into(), background: p.background.into(), mm: p.mm.unwrap_or(0.0) }).collect()
}

/// The preset a paper (spacing in points) is, "" for none ("Genau").
#[uniffi::export]
pub fn paper_preset_of(background: crate::FfiBackground, spacing: f32) -> String {
    n0te_core::paper::preset_of(background.into(), spacing).map(|p| p.id.to_string()).unwrap_or_default()
}

/// A spacing stretched by a drag from `from` to `to` px, within the limits.
#[uniffi::export]
pub fn paper_stretched(spacing: f32, from: f32, to: f32) -> f32 {
    n0te_core::paper::stretched(spacing, from, to)
}

/// "5 mm", "8,5 mm".
#[uniffi::export]
pub fn paper_spacing_label(spacing: f32) -> String {
    n0te_core::paper::spacing_label(spacing)
}

/// A page dragged to `width` × `height` pt: the format it is near (within `share`), else that
/// size in whole millimetres: [width, height].
#[uniffi::export]
pub fn page_size_snap(width: f32, height: f32, share: f32) -> Vec<f32> {
    let (w, h) = n0te_core::format::snap(width, height, share);
    vec![w, h]
}
