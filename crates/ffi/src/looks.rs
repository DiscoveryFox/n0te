//! A design's look for the Android app (1.0, package W): the outlines of cut and hand-drawn
//! shapes, the backdrops behind the library and the settings, the little sounds, which design
//! shows when (per folder, day and night, Lesbarkeits-Schutz) and the Werkstatt. All of it is
//! core's (`chrome`, `sounds`, `design_pick`, `workshop`); this only carries it across.

use std::path::Path;

use n0te_core::chrome;
use n0te_core::design::{self, Design};
use n0te_core::design_pick::{self, DayNight, Now, Plan, Schedule};
use n0te_core::look::{Backdrop, BackdropKind, Corner, Sounds};
use n0te_core::sounds::{self, Cue};
use n0te_core::workshop::{self, Kind, Part};

use crate::design::FfiDesign;
use crate::{N0teError, R};

// --- shapes and backdrops -----------------------------------------------------------------------------

/// The track of a switch that is off and the rest of a slider's (0xRRGGBB): a quiet tint that can
/// always be told from the accent (core `design::off_track`).
#[uniffi::export]
pub fn design_off_track(surface: u32, text: u32, accent: u32, muted: u32, dark: bool, glass: bool) -> u32 {
    design::off_track(surface, text, accent, muted, dark, glass)
}

/// The outline of a `w` × `h` box `inset` from its edge for cut or hand-drawn corners and hand
/// lines, as x, y pairs (a closed polygon). `corner`: "round", "square", "cut", "hand".
#[uniffi::export]
pub fn look_outline(w: f32, h: f32, inset: f32, r: f32, corner: String, hand: bool, seed: u32) -> Vec<f32> {
    let c = Corner::parse(&corner).unwrap_or(Corner::Round);
    chrome::outline(w, h, inset, r, c, hand, seed).into_iter().flatten().collect()
}

/// The corner radii (top left, top right, bottom right, bottom left) a hand-drawn shape gets.
#[uniffi::export]
pub fn look_radii(corner: String, r: f32, seed: u32) -> Vec<f32> {
    chrome::corner_radii(Corner::parse(&corner).unwrap_or(Corner::Round), r, seed).to_vec()
}

/// A blot of paint in a `w` x `h` box (x, y pairs), the paint of blot `i`, and a pencil with its
/// point down (core `chrome::pencil`: body 4 points, wood 3, lead 3).
#[uniffi::export]
pub fn look_blot(w: f32, h: f32, seed: u32) -> Vec<f32> {
    chrome::blot(w, h, seed).into_iter().flatten().collect()
}

#[uniffi::export]
pub fn look_blot_colour(accent: u32, i: u32) -> u32 {
    chrome::blot_colour(accent, i)
}

#[uniffi::export]
pub fn look_pencil(w: f32, h: f32) -> Vec<f32> {
    chrome::pencil(w, h).into_iter().flatten().collect()
}

/// A seed for an element's name (stable: the same name draws the same).
#[uniffi::export]
pub fn look_seed(name: String) -> u32 {
    chrome::seed_of(&name)
}

/// One thing to draw for a backdrop: `kind` "gradient" (colors top to bottom, over the whole
/// area), "line" (x0, y0, x1, y1, width), "dot" (x, y, r) or "blot" (x, y, r: the colour in the
/// middle fading to nothing); colours 0xRRGGBB with `alpha`.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPrim {
    pub kind: String,
    pub v: Vec<f32>,
    pub colors: Vec<u32>,
    pub alpha: f32,
}

/// What to draw for a backdrop (`kind` as the look names it) on a `w` × `h` dp area.
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn look_backdrop(kind: String, colors: Vec<u32>, step: f32, background: u32, accent: u32, text: u32, w: f32, h: f32) -> Vec<FfiPrim> {
    let Some(kind) = BackdropKind::from_id(&kind) else { return Vec::new() };
    let b = Backdrop { kind, colors, step };
    chrome::backdrop(&b, background, accent, text, w, h)
        .into_iter()
        .map(|p| match p {
            chrome::Prim::Gradient { colors } => FfiPrim { kind: "gradient".into(), v: Vec::new(), colors, alpha: 1.0 },
            chrome::Prim::Line { x0, y0, x1, y1, width, color, alpha } => FfiPrim { kind: "line".into(), v: vec![x0, y0, x1, y1, width], colors: vec![color], alpha },
            chrome::Prim::Dot { x, y, r, color, alpha } => FfiPrim { kind: "dot".into(), v: vec![x, y, r], colors: vec![color], alpha },
            chrome::Prim::Blot { x, y, r, color, alpha } => FfiPrim { kind: "blot".into(), v: vec![x, y, r], colors: vec![color], alpha },
        })
        .collect()
}

/// The sound of `cue` ("tap", "toggle", "saved") in the kind `sounds` ("soft", "click", "retro",
/// "paper"): 16-bit mono samples at [`look_sound_rate`] Hz (empty: none).
#[uniffi::export]
pub fn look_sound(sounds: String, cue: String) -> Vec<i16> {
    match (Sounds::parse(&sounds), Cue::parse(&cue)) {
        (Some(s), Some(c)) => sounds::pcm(s, c),
        _ => Vec::new(),
    }
}

#[uniffi::export]
pub fn look_sound_rate() -> u32 {
    sounds::RATE
}

// --- which design shows when ------------------------------------------------------------------------

/// The design to show: its id and, when one that was asked for couldn't be used, why (German
/// and English; empty when all is well).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPick {
    pub id: String,
    pub why_de: String,
    pub why_en: String,
}

/// The settings that decide it, as the app stores them.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPlan {
    pub chosen: String,
    /// "Eigenes Design je Ordner" and the folders' designs ("folder\tid" lines).
    pub folders_on: bool,
    pub folders: String,
    /// "Tag und Nacht", the two designs and when ("sun" or "fixed:420-1140").
    pub day_night_on: bool,
    pub day: String,
    pub night: String,
    pub schedule: String,
}

fn plan(p: &FfiPlan) -> Plan {
    Plan {
        chosen: p.chosen.clone(),
        folders: p.folders_on.then(|| design_pick::parse_folders(&p.folders)),
        day_night: p.day_night_on.then(|| DayNight { day: if p.day.is_empty() { p.chosen.clone() } else { p.day.clone() }, night: p.night.clone(), schedule: Schedule::from_text(&p.schedule) }),
    }
}

/// Which design shows for `folder` (none: the library's top or no notebook) now: `minute` after
/// local midnight, `day_of_year`, `utc_offset` minutes. `dir`: the imported designs.
#[uniffi::export]
pub fn design_pick(p: FfiPlan, folder: Option<String>, minute: u32, day_of_year: u32, utc_offset: i32, dir: String) -> FfiPick {
    let user = design::load_dir(Path::new(&dir));
    let now = Now { minute: minute.min(1439) as u16, day_of_year: day_of_year.clamp(1, 366) as u16, utc_offset };
    let (id, why) = design_pick::pick(&plan(&p), folder.as_deref(), now, &user);
    FfiPick { id, why_de: why.as_ref().map(|w| w.de.clone()).unwrap_or_default(), why_en: why.map(|w| w.en).unwrap_or_default() }
}

/// The folders' designs with `folder`'s set ("" or none: it follows its parents again).
#[uniffi::export]
pub fn design_folders_set(rules: String, folder: String, design: Option<String>) -> String {
    design_pick::format_folders(&design_pick::set_folder(&design_pick::parse_folders(&rules), &folder, design.as_deref()))
}

/// The design `folder` itself was given (not its parents'); None: none.
#[uniffi::export]
pub fn design_folder_own(rules: String, folder: String) -> Option<String> {
    let f = n0te_core::notebook::folder_path(&folder);
    design_pick::parse_folders(&rules).into_iter().find(|(r, _)| *r == f).map(|(_, d)| d)
}

/// Sunrise and sunset today (local minutes after midnight), guessed from the time zone.
#[uniffi::export]
pub fn design_sun_times(day_of_year: u32, utc_offset: i32) -> Vec<u32> {
    let d = day_of_year.clamp(1, 366) as u16;
    let (lat, lon) = design_pick::guess_place(utc_offset, d);
    design_pick::sun_times(d, lat, lon, utc_offset).map(|(a, b)| vec![a as u32, b as u32]).unwrap_or_default()
}

// --- the Werkstatt ------------------------------------------------------------------------------------

/// A part of the app in the Werkstatt's left column.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPart {
    pub id: String,
    pub name: String,
    /// The glyph's name (Icons.kt).
    pub glyph: String,
}

/// A control: `kind` "segments", "swatches", "list", "slider", "switch", "color", "words";
/// sliders from `lo` to `hi` in `step`s, shown with `unit`.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiControl {
    pub key: String,
    pub name: String,
    pub kind: String,
    pub lo: f32,
    pub hi: f32,
    pub step: f32,
    pub unit: String,
}

/// A choice of a control: its value, its name, the face to show the name in ("" n0te's).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiLookChoice {
    pub value: String,
    pub name: String,
    pub face: String,
}

#[uniffi::export]
pub fn workshop_parts(english: bool) -> Vec<FfiPart> {
    Part::ALL.iter().map(|p| FfiPart { id: p.id().into(), name: p.name(english).into(), glyph: p.glyph().name() }).collect()
}

/// The controls of a part ("Einfach" or, `exact`, "Genau").
#[uniffi::export]
pub fn workshop_controls(part: String, exact: bool, english: bool) -> Vec<FfiControl> {
    let Some(p) = Part::from_id(&part) else { return Vec::new() };
    workshop::controls(p, exact)
        .into_iter()
        .map(|c| {
            let (kind, lo, hi, step) = match c.kind {
                Kind::Segments => ("segments", 0.0, 0.0, 0.0),
                Kind::Swatches => ("swatches", 0.0, 0.0, 0.0),
                Kind::List => ("list", 0.0, 0.0, 0.0),
                Kind::Slider { lo, hi, step } => ("slider", lo, hi, step),
                Kind::Switch => ("switch", 0.0, 0.0, 0.0),
                Kind::Color => ("color", 0.0, 0.0, 0.0),
                Kind::Words => ("words", 0.0, 0.0, 0.0),
            };
            FfiControl { key: c.key.into(), name: c.name(english).into(), kind: kind.into(), lo, hi, step, unit: c.unit.into() }
        })
        .collect()
}

#[uniffi::export]
pub fn workshop_options(key: String, english: bool) -> Vec<FfiLookChoice> {
    workshop::options(&key).into_iter().map(|c| FfiLookChoice { value: c.value, name: if english { c.en } else { c.de }, face: c.face.into() }).collect()
}

/// The Werkstatt's copy, read from its file (hard-to-read colours allowed while it is worked on).
fn draft(json: &str) -> R<Design> {
    design::parse_lenient(json).map(|p| p.design).map_err(|e| N0teError::Failed { msg: e.iter().map(|p| p.text(false)).collect::<Vec<_>>().join("\n") })
}

#[uniffi::export]
pub fn workshop_get(json: String, key: String) -> String {
    draft(&json).map(|d| workshop::get(&d, &key)).unwrap_or_default()
}

/// What a row shows for `key` ("1 px", "Keiner").
#[uniffi::export]
pub fn workshop_shown(json: String, key: String, english: bool) -> String {
    draft(&json).map(|d| workshop::shown(&d, &key, english)).unwrap_or_default()
}

#[uniffi::export]
pub fn workshop_set(json: String, key: String, value: String) -> R<FfiDesign> {
    Ok(FfiDesign::from(&workshop::set(&draft(&json)?, &key, &value)))
}

#[uniffi::export]
pub fn workshop_set_word(json: String, key: String, english: bool, word: String) -> R<FfiDesign> {
    Ok(FfiDesign::from(&workshop::set_word(&draft(&json)?, &key, english, &word)))
}

/// A copy of the design in `json` to work on, with an id free among the designs in `dir`.
#[uniffi::export]
pub fn workshop_copy(json: String, dir: String, english: bool) -> R<FfiDesign> {
    let d = draft(&json)?;
    Ok(FfiDesign::from(&workshop::copy_of(&d, &design::load_dir(Path::new(&dir)), english)))
}

/// The copy renamed.
#[uniffi::export]
pub fn workshop_rename(json: String, name: String) -> R<FfiDesign> {
    let mut d = draft(&json)?;
    let n: String = name.trim().chars().filter(|c| !c.is_control()).take(design::MAX_NAME).collect();
    if !n.is_empty() {
        d.name = n;
    }
    Ok(FfiDesign::from(&d))
}

/// Hard-to-read colours of the copy, as on import: errors (it can't be saved or shown) and
/// warnings.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiProblems {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

#[uniffi::export]
pub fn workshop_problems(json: String, english: bool) -> FfiProblems {
    match draft(&json) {
        Ok(d) => {
            let (e, w) = workshop::problems(&d);
            FfiProblems { errors: e.iter().map(|p| p.text(english)).collect(), warnings: w.iter().map(|p| p.text(english)).collect() }
        }
        Err(e) => FfiProblems { errors: vec![e.to_string()], warnings: Vec::new() },
    }
}

#[uniffi::export]
pub fn workshop_fix(json: String) -> R<FfiDesign> {
    Ok(FfiDesign::from(&workshop::fix(&draft(&json)?)))
}

#[uniffi::export]
pub fn workshop_surprise(json: String, seed: u64) -> R<FfiDesign> {
    Ok(FfiDesign::from(&workshop::surprise(&draft(&json)?, seed)))
}

/// The copy in the colours of a picture (RGBA pixels, `w` × `h`; a small one is enough).
#[uniffi::export]
pub fn workshop_from_photo(json: String, rgba: Vec<u8>, w: u32, h: u32) -> R<FfiDesign> {
    let pal = workshop::palette(&rgba, w, h);
    Ok(FfiDesign::from(&workshop::from_palette(&draft(&json)?, &pal)))
}

/// Saves the copy into `dir` as an imported design (refused while its colours are hard to read).
#[uniffi::export]
pub fn workshop_save(dir: String, json: String) -> R<FfiDesign> {
    let mut d = draft(&json)?;
    let (errors, _) = workshop::problems(&d);
    if let Some(e) = errors.first() {
        return Err(N0teError::Failed { msg: e.text(false) });
    }
    d.builtin = false;
    if design::builtins().iter().any(|b| b.id == d.id) {
        d.id = format!("my-{}", d.id);
    }
    design::save(Path::new(&dir), &d).map_err(|e| N0teError::Failed { msg: e.to_string() })?;
    Ok(FfiDesign::from(&d))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_werkstatt_crosses_the_bridge() {
        assert_eq!(workshop_parts(false).len(), 11);
        assert_eq!(workshop_parts(false)[0].name, "Überall");
        let c = workshop_controls("everywhere".into(), false, false);
        assert_eq!(c[0].key, "mood");
        assert_eq!(workshop_options("corners".into(), false).len(), 5);
        let nothing = design::to_json(&design::builtins()[0]);
        let dir = std::env::temp_dir().join(format!("n0te-ffi-werkstatt-{}", std::process::id()));
        let dir_s = dir.to_string_lossy().to_string();
        let copy = workshop_copy(nothing, dir_s.clone(), false).unwrap();
        assert!(!copy.builtin && copy.name == "Nothing (eigen)");
        let d = workshop_set(copy.json.clone(), "accent".into(), "#2f6fed".into()).unwrap();
        assert_eq!(d.accent, 0x2F6FED);
        assert_eq!(workshop_shown(d.json.clone(), "shadow".into(), false), "Keiner");
        let bad = workshop_set(d.json.clone(), "c.text".into(), "#000000".into()).unwrap();
        assert!(!workshop_problems(bad.json.clone(), false).errors.is_empty());
        assert!(workshop_save(dir_s.clone(), bad.json.clone()).is_err(), "hard to read: not saved");
        let fixed = workshop_fix(bad.json).unwrap();
        let saved = workshop_save(dir_s.clone(), fixed.json).unwrap();
        assert!(crate::design::design_imported(dir_s.clone()).iter().any(|x| x.id == saved.id));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn shapes_sounds_and_picks_cross_the_bridge() {
        assert_eq!(look_outline(100.0, 40.0, 0.0, 8.0, "cut".into(), false, 0).len(), 16);
        assert_eq!(look_radii("square".into(), 9.0, 1), vec![0.0; 4]);
        assert!(!look_backdrop("grid".into(), vec![], 24.0, 0, 0, 0xFFFFFF, 200.0, 200.0).is_empty());
        assert!(look_backdrop("nope".into(), vec![], 24.0, 0, 0, 0, 10.0, 10.0).is_empty());
        assert!(!look_sound("retro".into(), "saved".into()).is_empty());
        assert!(look_sound("none".into(), "saved".into()).is_empty());
        let p = FfiPlan { chosen: "nothing".into(), folders_on: true, folders: "Uni\tarcade".into(), day_night_on: false, day: String::new(), night: String::new(), schedule: "sun".into() };
        assert_eq!(design_pick(p.clone(), Some("Uni/Analysis".into()), 600, 10, 60, "/nonexistent".into()).id, "arcade");
        assert_eq!(design_pick(p, None, 600, 10, 60, "/nonexistent".into()).id, "nothing");
        let rules = design_folders_set(String::new(), "Uni".into(), Some("aquarell".into()));
        assert_eq!(design_folder_own(rules.clone(), "Uni".into()), Some("aquarell".into()));
        assert_eq!(design_folder_own(rules, "Uni/X".into()), None);
        assert_eq!(design_sun_times(172, 120).len(), 2);
    }
}
