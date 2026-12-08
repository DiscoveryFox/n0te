//! Handwriting → LaTeX on the device, without a laptop or an account: the lasso's picture of a
//! formula goes through Pix2Text-MFR (TrOCR retrained on formulas; MIT), downloaded once with
//! one tap ([`files::install`]) and run by tract (pure Rust: Windows, Linux, Android, iPad alike).
//!
//! The picture is squeezed to 384 × 384 (what the model was trained on), the encoder reads it,
//! the decoder writes tokens one by one (greedy) until the end token.

pub mod files;
pub mod tokens;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tract_onnx::prelude::*;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Formel-Leser nicht geladen")]
    Missing,
    #[error("Datei: {0}")]
    Io(String),
    #[error("Download: {0}")]
    Net(String),
    #[error("Datei kaputt angekommen: {0}")]
    Damaged(String),
    #[error("abgebrochen")]
    Cancelled,
    #[error("Bild: {0}")]
    Picture(String),
    #[error("Modell: {0}")]
    Model(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// The longest formula it writes (tokens): a page-wide one fits easily.
const MAX_TOKENS: usize = 400;
const SIDE: usize = 384;

type Plan = std::sync::Arc<TypedRunnableModel>;

struct Model {
    dir: PathBuf,
    encoder: Plan,
    decoder: Plan,
    vocab: tokens::Vocab,
}

/// The loaded model (loading takes a few seconds: kept for the next formula).
static LOADED: Mutex<Option<Model>> = Mutex::new(None);

/// Drops the loaded model (it was deleted, or memory is wanted back).
pub fn forget() {
    *LOADED.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

/// The LaTeX of the formula in picture `image` (PNG or JPEG: dark writing on a light ground),
/// with the model in `dir` ([`files::dir`]).
pub fn read(dir: &Path, image: &[u8]) -> Result<String> {
    if !files::installed(dir) {
        return Err(Error::Missing);
    }
    let pixels = prepare(image)?;
    let mut slot = LOADED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if slot.as_ref().is_none_or(|m| m.dir != dir) {
        *slot = Some(load(dir)?);
    }
    let m = slot.as_ref().expect("loaded");
    run(m, pixels)
}

fn model_err(e: impl std::fmt::Display) -> Error {
    Error::Model(e.to_string())
}

fn load(dir: &Path) -> Result<Model> {
    let encoder = tract_onnx::onnx()
        .model_for_path(dir.join("encoder_model.onnx"))
        .and_then(|m| m.with_input_fact(0, f32::fact([1, 3, SIDE, SIDE]).into()))
        .and_then(|m| m.into_optimized())
        .and_then(|m| m.into_runnable())
        .map_err(model_err)?;
    let dec = tract_onnx::onnx().model_for_path(dir.join("decoder_model.onnx")).map_err(model_err)?;
    let seq = dec.symbols.sym("S");
    // The encoder's output: (1, patches + 2, hidden), the decoder reads it whole each step.
    let hidden = encoder.model().output_fact(0).map_err(model_err)?.shape.as_concrete().map(|s| s.to_vec()).ok_or_else(|| model_err("encoder output shape"))?;
    let decoder = dec
        .with_input_fact(0, i64::fact(&[1.to_dim(), seq.to_dim()]).into())
        .and_then(|m| m.with_input_fact(1, f32::fact(hidden.as_slice()).into()))
        .and_then(|m| m.into_optimized())
        .and_then(|m| m.into_runnable())
        .map_err(model_err)?;
    let vocab = tokens::Vocab::parse(&std::fs::read_to_string(dir.join("tokenizer.json")).map_err(|e| Error::Io(e.to_string()))?).map_err(Error::Model)?;
    Ok(Model { dir: dir.to_path_buf(), encoder, decoder, vocab })
}

/// The picture as the model wants it: RGB 384 × 384 (bicubic), values -1..1.
fn prepare(image: &[u8]) -> Result<Tensor> {
    let img = image::load_from_memory(image).map_err(|e| Error::Picture(e.to_string()))?;
    // Transparent parts (a lasso picture) are paper: white.
    let rgba = img.to_rgba8();
    let mut rgb = image::RgbImage::new(rgba.width(), rgba.height());
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = p[3] as f32 / 255.0;
        let mix = |c: u8| (c as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        rgb.put_pixel(x, y, image::Rgb([mix(p[0]), mix(p[1]), mix(p[2])]));
    }
    let r = image::imageops::resize(&rgb, SIDE as u32, SIDE as u32, image::imageops::FilterType::CatmullRom);
    let mut x = tract_ndarray::Array4::<f32>::zeros((1, 3, SIDE, SIDE));
    for (px, py, p) in r.enumerate_pixels() {
        for c in 0..3 {
            x[[0, c, py as usize, px as usize]] = (p[c] as f32 / 255.0 - 0.5) / 0.5;
        }
    }
    Ok(x.into_tensor())
}

fn run(m: &Model, pixels: Tensor) -> Result<String> {
    let out = m.encoder.run(tvec!(pixels.into())).map_err(model_err)?;
    let hidden = out[0].clone();
    let mut ids: Vec<i64> = vec![tokens::START];
    for _ in 0..MAX_TOKENS {
        let input = tract_ndarray::Array2::from_shape_vec((1, ids.len()), ids.clone()).map_err(model_err)?;
        let o = m.decoder.run(tvec!(input.into_tensor().into(), hidden.clone())).map_err(model_err)?;
        let logits = o[0].to_plain_array_view::<f32>().map_err(model_err)?;
        let last = logits.index_axis(tract_ndarray::Axis(1), ids.len() - 1);
        let best = last.iter().enumerate().fold((0usize, f32::MIN), |a, (i, &v)| if v > a.1 { (i, v) } else { a }).0 as i64;
        if best == tokens::END {
            break;
        }
        ids.push(best);
    }
    let latex = m.vocab.decode(&ids[1..]);
    if latex.is_empty() { Err(Error::Model("nichts erkannt".into())) } else { Ok(latex) }
}

#[cfg(test)]
mod tests {
    /// With the real model (N0TE_FORMULA_DIR = its folder, N0TE_FORMULA_PNG = a picture of
    /// "x² + 1 = y"): it reads the formula. Skipped without them (tests never download).
    #[test]
    fn reads_a_printed_formula_when_the_model_is_here() {
        let (Some(dir), Some(png)) = (std::env::var_os("N0TE_FORMULA_DIR"), std::env::var_os("N0TE_FORMULA_PNG")) else { return };
        let latex = super::read(std::path::Path::new(&dir), &std::fs::read(png).unwrap()).unwrap();
        assert_eq!(latex, "x^{2}+1=y");
    }

    #[test]
    fn without_the_model_it_says_so() {
        let dir = std::env::temp_dir().join("n0te-formula-none");
        assert!(matches!(super::read(&dir, b"png"), Err(super::Error::Missing)));
    }
}
