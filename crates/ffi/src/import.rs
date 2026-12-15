//! The import dialogs' choices (core `import`): folders for a new notebook, where a PDF's pages
//! go in a notebook, the PDFs to suggest.

use n0te_core::import::{self, Place};

use crate::{NotebookHandle, lock};

/// A folder to choose: its path, name, the path it lies in ("Uni › WS26") and depth.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiFolderChoice {
    pub path: String,
    pub name: String,
    pub within: String,
    pub depth: u32,
}

/// The folders used lately, then the rest (a tree; with a search: the hits).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiFolderChoices {
    pub recent: Vec<FfiFolderChoice>,
    pub all: Vec<FfiFolderChoice>,
}

fn choice(c: import::FolderChoice) -> FfiFolderChoice {
    FfiFolderChoice { path: c.path, name: c.name, within: c.within, depth: c.depth as u32 }
}

/// The folders to offer for a new notebook (core `folder_choices`): `folders` all there are,
/// `used` the notebooks' folders, the one changed last first.
#[uniffi::export]
pub fn folder_choices(folders: Vec<String>, used: Vec<String>, query: String, max_recent: u32) -> FfiFolderChoices {
    let c = import::folder_choices(folders.iter().map(String::as_str), used.iter().map(String::as_str), &query, max_recent as usize);
    FfiFolderChoices { recent: c.recent.into_iter().map(choice).collect(), all: c.all.into_iter().map(choice).collect() }
}

/// A PDF to suggest: its path or URI, when (ms), taken in before.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiRecentFile {
    pub path: String,
    pub at: u64,
    pub used: bool,
}

/// A path or URI with a time (ms).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiFileAt {
    pub path: String,
    pub at: u64,
}

/// The PDFs to suggest (core `recent_files`): the ones taken in lately (`gone`: left out),
/// then the newest found, at most `max`.
#[uniffi::export]
pub fn recent_files(used: Vec<FfiFileAt>, found: Vec<FfiFileAt>, gone: Vec<String>, max: u32) -> Vec<FfiRecentFile> {
    let pair = |v: Vec<FfiFileAt>| v.into_iter().map(|f| (f.path, f.at)).collect::<Vec<_>>();
    import::recent_files(&pair(used), &pair(found), |p| !gone.iter().any(|g| g == p), max as usize).into_iter().map(|r| FfiRecentFile { path: r.path, at: r.at, used: r.used }).collect()
}

/// `path` noted as taken in at `at` in the list of those taken in lately (newest first, at most `max`).
#[uniffi::export]
pub fn note_used_file(list: Vec<FfiFileAt>, path: String, at: u64, max: u32) -> Vec<FfiFileAt> {
    let list: Vec<(String, u64)> = list.into_iter().map(|f| (f.path, f.at)).collect();
    import::note_used(&list, &path, at, max as usize).into_iter().map(|(path, at)| FfiFileAt { path, at }).collect()
}

/// Where pages go in the notebook: (parent group or none, index).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPlaceAt {
    pub parent: Option<String>,
    pub index: u32,
}

#[uniffi::export]
impl NotebookHandle {
    /// Where pages placed at `place` ("start", "end", "after:<node>"; else the end) go (core
    /// `import::position`).
    pub fn import_place(&self, place: String) -> FfiPlaceAt {
        let rows = lock(&self.nb).outline(true);
        let (parent, index) = import::position(&rows, &Place::from_key(&place));
        FfiPlaceAt { parent, index: index as u32 }
    }
}

#[uniffi::export]
impl NotebookHandle {
    /// What an export will hold, in the PDF's order (core `import::export_list`): the sheet ids,
    /// all or the `selected` ones, side sheets after their page or all at the end.
    pub fn export_list(&self, selected: Option<Vec<String>>, sides_at_end: bool) -> Vec<String> {
        let order = if sides_at_end { n0te_core::notebook::ExportOrder::SidesAtEnd } else { n0te_core::notebook::ExportOrder::Inline };
        import::export_list(&lock(&self.nb), selected.as_deref(), order)
    }
}
