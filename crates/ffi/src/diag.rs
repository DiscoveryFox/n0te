//! Test mode for the Android app (see `n0te_platform::diag`): the record lives in the app's
//! cache folder; the app adds its own events (touches, screens, taps) and pictures of the
//! screen, the Rust side adds sync and cloud events, and one call packs it all into a zip to
//! share.

use std::path::PathBuf;

use n0te_platform::diag;

use crate::{N0teError, R};

/// Where the record goes (the app's cache folder) and this process's name in it. Call once at
/// start, before anything else is logged.
#[uniffi::export]
pub fn diag_init(dir: String) {
    diag::init(Some(PathBuf::from(dir)), "android");
}

/// Turns test mode on (a fresh record) or off.
#[uniffi::export]
pub fn diag_set_enabled(on: bool) -> R<()> {
    diag::set_enabled(on).map_err(|e| N0teError::Failed { msg: e.to_string() })
}

#[uniffi::export]
pub fn diag_enabled() -> bool {
    diag::enabled()
}

/// An event from the app ("touch", "ui", "screen", "error" …).
#[uniffi::export]
pub fn diag_log(category: String, message: String) {
    if category.starts_with("error") {
        diag::error(category.trim_start_matches("error:").trim_start_matches("error"), message);
    } else {
        diag::log(&category, message);
    }
}

/// A picture of the screen (JPEG).
#[uniffi::export]
pub fn diag_frame(jpeg: Vec<u8>) {
    diag::frame(&jpeg);
}

/// (events, pictures, bytes) recorded so far.
#[uniffi::export]
pub fn diag_summary() -> Vec<u64> {
    let (e, f, b) = diag::summary();
    vec![e as u64, f as u64, b]
}

/// Packs the record into a zip in `out_dir` with the extra files (names and contents side by
/// side: device facts, the app's log, crash reports). Returns the zip's path.
#[uniffi::export]
pub fn diag_export(out_dir: String, names: Vec<String>, contents: Vec<Vec<u8>>) -> R<String> {
    let extra: Vec<(String, Vec<u8>)> = names.into_iter().zip(contents).collect();
    diag::export(&PathBuf::from(out_dir), &extra).map(|p| p.to_string_lossy().into_owned()).map_err(|e| N0teError::Failed { msg: e.to_string() })
}
