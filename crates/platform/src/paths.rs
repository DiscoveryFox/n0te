//! Where n0te keeps things. Linux (and every other Unix) follows the XDG base directories
//! exactly as n0te always did; Windows uses the user's known folders: roaming AppData for the
//! library and the settings, local AppData for caches and the service's scratch files.
//!
//! | What | Linux | Windows |
//! |---|---|---|
//! | [`library_root`] | `$N0TE_LIBRARY`, else `$XDG_DATA_HOME/n0te` (`~/.local/share/n0te`) | `$N0TE_LIBRARY`, else `%APPDATA%\n0te` |
//! | [`config_dir`] | `$XDG_CONFIG_HOME/n0te` (`~/.config/n0te`) | `%APPDATA%\n0te\config` |
//! | [`cache_dir`] | `$XDG_CACHE_HOME/n0te` (`~/.cache/n0te`) | `%LOCALAPPDATA%\n0te\cache` |
//! | [`runtime_dir`] | `$XDG_RUNTIME_DIR`, else `<library>/sync` | `%LOCALAPPDATA%\n0te\run` |
//! | [`downloads`] | `~/Downloads` | the Downloads known folder, else `%USERPROFILE%\Downloads` |
//!
//! iOS / iPadOS (the iPad app): everything stays in the app's container (`$HOME` there): the
//! library in `Library/Application Support/n0te` (backed up, not shown in Files), settings in
//! its `config`, caches in `Library/Caches/n0te`, scratch in `tmp/n0te`; Downloads, Documents and
//! Desktop are all the app's `Documents` folder, which the Files app shows as "n0te" (exports
//! land there, PDFs put there can be imported).

//!
//! `$N0TE_HOME` (or [`keep_apart`], which every test calls) puts all of it under one folder on
//! every system: a second n0te for trying things out that shares nothing with the person's own,
//! neither notebooks nor settings nor the sync service. `$N0TE_LIBRARY` and the `XDG_` variables
//! still pick a folder of their own, as long as they don't name the person's usual one.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

static APART: OnceLock<PathBuf> = OnceLock::new();

/// From now on everything of n0te in this process lies under `dir` (the first call counts).
/// Tests call it before anything else: they must never read or write the person's own n0te.
pub fn keep_apart(dir: &Path) {
    let _ = APART.set(dir.to_path_buf());
}

/// The folder this n0te keeps to instead of the person's usual ones.
pub fn apart() -> Option<PathBuf> {
    APART.get().cloned().or_else(|| var("N0TE_HOME").filter(|p| !p.as_os_str().is_empty()))
}

/// An `XDG_` variable, unless this n0te is kept apart and the variable names the usual folder
/// (desktops set some of them for every program).
#[cfg(not(any(windows, target_os = "ios")))]
fn xdg(name: &str, usual: &str) -> Option<PathBuf> {
    let v = var(name)?;
    let is_usual = match name {
        "XDG_RUNTIME_DIR" => v.starts_with(usual),
        _ => home().is_some_and(|h| v == h.join(usual)),
    };
    if is_usual && apart().is_some() { None } else { Some(v) }
}

/// The user's home folder: `$HOME`; Windows: the profile folder (`%USERPROFILE%`).
pub fn home() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        crate::win::known_folder(&windows_sys::Win32::UI::Shell::FOLDERID_Profile).or_else(|| var("USERPROFILE"))
    }
    #[cfg(not(windows))]
    {
        var("HOME")
    }
}

/// The n0te library: `$N0TE_LIBRARY`, else `$XDG_DATA_HOME/n0te` (`~/.local/share/n0te`);
/// Windows: `%APPDATA%\n0te`. The sync service and the apps must agree on it.
pub fn library_root() -> PathBuf {
    if let Some(p) = var("N0TE_LIBRARY") {
        return p;
    }
    #[cfg(not(any(windows, target_os = "ios")))]
    if let Some(p) = xdg("XDG_DATA_HOME", ".local/share") {
        return p.join("n0te");
    }
    if let Some(a) = apart() {
        return a.join("library");
    }
    #[cfg(windows)]
    {
        roaming().join("n0te")
    }
    #[cfg(target_os = "ios")]
    {
        container().join("Library/Application Support/n0te")
    }
    #[cfg(not(any(windows, target_os = "ios")))]
    {
        home().map(|h| h.join(".local/share")).unwrap_or_else(|| PathBuf::from(".")).join("n0te")
    }
}

/// Models downloaded on request (the formula reader): `<library>/models` (the library ignores
/// folders it doesn't know; the cloud takes notebooks only); Windows: `%LOCALAPPDATA%\n0te\models`
/// (120 MB must not roam with the profile).
pub fn models_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(a) = apart() {
            return a.join("models");
        }
        local().join("n0te").join("models")
    }
    #[cfg(not(windows))]
    {
        library_root().join("models")
    }
}

/// Settings of the apps: `$XDG_CONFIG_HOME/n0te` (`~/.config/n0te`); Windows:
/// `%APPDATA%\n0te\config` (the library ignores folders it doesn't know).
pub fn config_dir() -> PathBuf {
    #[cfg(not(any(windows, target_os = "ios")))]
    if let Some(p) = xdg("XDG_CONFIG_HOME", ".config") {
        return p.join("n0te");
    }
    if let Some(a) = apart() {
        return a.join("config");
    }
    #[cfg(windows)]
    {
        roaming().join("n0te").join("config")
    }
    #[cfg(target_os = "ios")]
    {
        container().join("Library/Application Support/n0te/config")
    }
    #[cfg(not(any(windows, target_os = "ios")))]
    {
        home().map(|h| h.join(".config")).unwrap_or_else(|| PathBuf::from(".")).join("n0te")
    }
}

/// Things that can be made again (rendered formulas …): `$XDG_CACHE_HOME/n0te`
/// (`~/.cache/n0te`); Windows: `%LOCALAPPDATA%\n0te\cache`.
pub fn cache_dir() -> PathBuf {
    #[cfg(not(any(windows, target_os = "ios")))]
    if let Some(p) = xdg("XDG_CACHE_HOME", ".cache") {
        return p.join("n0te");
    }
    if let Some(a) = apart() {
        return a.join("cache");
    }
    #[cfg(windows)]
    {
        local().join("n0te").join("cache")
    }
    #[cfg(target_os = "ios")]
    {
        container().join("Library/Caches/n0te")
    }
    #[cfg(not(any(windows, target_os = "ios")))]
    {
        home().unwrap_or_default().join(".cache").join("n0te")
    }
}

/// The sync service's private scratch folder: its socket (Unix), pictures from devices
/// (`n0te-sync screenshot`), its log (Windows). `$XDG_RUNTIME_DIR`, else `<library>/sync`;
/// Windows: `%LOCALAPPDATA%\n0te\run`. Not created here.
pub fn runtime_dir() -> PathBuf {
    #[cfg(not(any(windows, target_os = "ios")))]
    if let Some(p) = xdg("XDG_RUNTIME_DIR", "/run/user") {
        return p;
    }
    if let Some(a) = apart() {
        return a.join("run");
    }
    #[cfg(windows)]
    {
        local().join("n0te").join("run")
    }
    #[cfg(target_os = "ios")]
    {
        container().join("tmp/n0te")
    }
    #[cfg(not(any(windows, target_os = "ios")))]
    {
        library_root().join("sync")
    }
}

/// The Downloads folder: `~/Downloads`; Windows: the Downloads known folder (wherever the
/// user moved it), else `%USERPROFILE%\Downloads`.
pub fn downloads() -> Option<PathBuf> {
    if let Some(a) = apart() {
        return Some(a.join("Downloads"));
    }
    #[cfg(windows)]
    {
        crate::win::known_folder(&windows_sys::Win32::UI::Shell::FOLDERID_Downloads).or_else(|| home().map(|h| h.join("Downloads")))
    }
    #[cfg(target_os = "ios")]
    {
        Some(container().join("Documents"))
    }
    #[cfg(not(any(windows, target_os = "ios")))]
    {
        home().map(|h| h.join("Downloads"))
    }
}

/// Documents: `~/Documents`; Windows: the Documents known folder (often in OneDrive).
pub fn documents() -> Option<PathBuf> {
    if let Some(a) = apart() {
        return Some(a.join("Documents"));
    }
    #[cfg(windows)]
    {
        crate::win::known_folder(&windows_sys::Win32::UI::Shell::FOLDERID_Documents).or_else(|| home().map(|h| h.join("Documents")))
    }
    #[cfg(target_os = "ios")]
    {
        Some(container().join("Documents"))
    }
    #[cfg(not(any(windows, target_os = "ios")))]
    {
        home().map(|h| h.join("Documents"))
    }
}

/// The desktop folder: `~/Desktop`; Windows: the Desktop known folder (often in OneDrive).
pub fn desktop() -> Option<PathBuf> {
    if let Some(a) = apart() {
        return Some(a.join("Desktop"));
    }
    #[cfg(windows)]
    {
        crate::win::known_folder(&windows_sys::Win32::UI::Shell::FOLDERID_Desktop).or_else(|| home().map(|h| h.join("Desktop")))
    }
    #[cfg(target_os = "ios")]
    {
        Some(container().join("Documents"))
    }
    #[cfg(not(any(windows, target_os = "ios")))]
    {
        home().map(|h| h.join("Desktop"))
    }
}

/// The app's container on iOS (`$HOME` is set to it), where it may write.
#[cfg(target_os = "ios")]
fn container() -> PathBuf {
    home().unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(windows)]
fn roaming() -> PathBuf {
    crate::win::known_folder(&windows_sys::Win32::UI::Shell::FOLDERID_RoamingAppData).or_else(|| var("APPDATA")).unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(windows)]
fn local() -> PathBuf {
    crate::win::known_folder(&windows_sys::Win32::UI::Shell::FOLDERID_LocalAppData).or_else(|| var("LOCALAPPDATA")).unwrap_or_else(roaming)
}

/// The size of the drive `p` is on and what this user may still write there, in bytes (None:
/// the folder isn't there).
pub fn disk_space(p: &Path) -> Option<(u64, u64)> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let wide: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
        let (mut free, mut total) = (0u64, 0u64);
        // SAFETY: a zero-terminated path and two numbers of ours to fill; the third isn't asked for.
        let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) };
        (ok != 0).then_some((total, free))
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let c = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
        // SAFETY: statvfs fills the struct we pass; the path is a valid C string.
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
            return None;
        }
        #[allow(clippy::unnecessary_cast)] // (the fields' types differ between systems)
        Some((s.f_blocks as u64 * s.f_frsize as u64, s.f_bavail as u64 * s.f_frsize as u64))
    }
}

#[cfg(all(test, unix, not(target_os = "ios")))]
mod tests {
    use super::*;

    /// Runs the test `name` of this binary again in a process with this environment.
    fn again(name: &str, env: &[(&str, &str)]) {
        let mut c = std::process::Command::new(std::env::current_exe().unwrap());
        c.args(["--exact", &format!("paths::tests::{name}"), "--ignored"]);
        for v in ["N0TE_HOME", "N0TE_LIBRARY", "XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_RUNTIME_DIR"] {
            c.env_remove(v);
        }
        let out = c.env("HOME", "/home/anna").envs(env.iter().copied()).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && text.contains("1 passed"), "{text}");
    }

    // (Only paths are worked out: none of these folders is touched.)
    #[test]
    fn folders() {
        again("usual", &[("XDG_RUNTIME_DIR", "/run/user/1000")]);
        again("kept_apart", &[("N0TE_HOME", "/tmp/x"), ("XDG_RUNTIME_DIR", "/run/user/1000"), ("XDG_CONFIG_HOME", "/home/anna/.config")]);
        again("chosen", &[("N0TE_HOME", "/tmp/x"), ("N0TE_LIBRARY", "/l"), ("XDG_RUNTIME_DIR", "/r"), ("XDG_CONFIG_HOME", "/c"), ("XDG_CACHE_HOME", "/k")]);
    }

    #[test]
    #[ignore = "run by `folders`"]
    fn usual() {
        assert_eq!(library_root(), Path::new("/home/anna/.local/share/n0te"));
        assert_eq!(config_dir(), Path::new("/home/anna/.config/n0te"));
        assert_eq!(cache_dir(), Path::new("/home/anna/.cache/n0te"));
        assert_eq!(runtime_dir(), Path::new("/run/user/1000"));
        assert_eq!(downloads().unwrap(), Path::new("/home/anna/Downloads"));
    }

    #[test]
    #[ignore = "run by `folders`"]
    fn kept_apart() {
        for p in [library_root(), config_dir(), cache_dir(), runtime_dir(), models_dir(), downloads().unwrap(), documents().unwrap(), desktop().unwrap()] {
            assert!(p.starts_with("/tmp/x"), "{}", p.display());
        }
        assert!(crate::ipc::Endpoint::service().path().starts_with("/tmp/x"));
    }

    #[test]
    #[ignore = "run by `folders`"]
    fn chosen() {
        assert_eq!(library_root(), Path::new("/l"));
        assert_eq!(config_dir(), Path::new("/c/n0te"));
        assert_eq!(cache_dir(), Path::new("/k/n0te"));
        assert_eq!(runtime_dir(), Path::new("/r"));
    }
}
