//! The formula reader on the tablet itself (n0te_formula): handwriting → LaTeX without a laptop.
//! The app passes its models folder (its files dir); the download runs on the caller's thread
//! (call it from a background thread) and reports how far it is through `formula_progress`.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::N0teError;

type R<T> = Result<T, N0teError>;

static DONE: AtomicU64 = AtomicU64::new(0);
static CANCEL: AtomicBool = AtomicBool::new(false);

fn err(e: n0te_formula::Error) -> N0teError {
    N0teError::Failed { msg: e.to_string() }
}

fn dir(models: &str) -> std::path::PathBuf {
    n0te_formula::files::dir(std::path::Path::new(models))
}

/// Whether the reader is there (downloaded in full) under `models`.
#[uniffi::export]
pub fn formula_installed(models: String) -> bool {
    n0te_formula::files::installed(&dir(&models))
}

/// What the download costs (bytes).
#[uniffi::export]
pub fn formula_size() -> u64 {
    n0te_formula::files::total_bytes()
}

/// Downloads the reader (blocking; about 120 MB, checked). `formula_progress` follows it.
#[uniffi::export]
pub fn formula_install(models: String) -> R<()> {
    CANCEL.store(false, Ordering::Relaxed);
    DONE.store(0, Ordering::Relaxed);
    n0te_formula::files::install(&dir(&models), &|done, _| DONE.store(done, Ordering::Relaxed), &CANCEL).map_err(err)
}

/// Bytes of the running download so far.
#[uniffi::export]
pub fn formula_progress() -> u64 {
    DONE.load(Ordering::Relaxed)
}

/// Stops a running download.
#[uniffi::export]
pub fn formula_cancel() {
    CANCEL.store(true, Ordering::Relaxed);
}

/// Deletes the reader.
#[uniffi::export]
pub fn formula_remove(models: String) -> R<()> {
    n0te_formula::files::remove(&dir(&models)).map_err(err)
}

/// The LaTeX of the formula in `image` (PNG/JPEG). Blocking (a few seconds the first time).
#[uniffi::export]
pub fn formula_read(models: String, image: Vec<u8>) -> R<String> {
    n0te_formula::read(&dir(&models), &image).map_err(err)
}
