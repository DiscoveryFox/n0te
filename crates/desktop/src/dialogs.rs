//! The system's own dialogs for choosing a folder or files (the computers; the iPad has its own
//! Files picker in `ios`):
//!
//! - **Windows**: the Explorer dialog (`IFileOpenDialog`, folders with `FOS_PICKFOLDERS`), in
//!   front of n0te's window.
//! - **Linux**: the desktop portal's file chooser (`org.freedesktop.portal.FileChooser`, the
//!   desktop's own dialog: GNOME, KDE, …); without a portal `zenity`, then `kdialog`.
//! - **iOS** and anything else: nothing (None, no files).
//!
//! Both calls **block** until the person chose or cancelled: call them off the UI thread, e.g.
//! `Task::perform(dialogs::off_thread(move || dialogs::pick_folder(title, None)), Msg::Picked)`.
//! Each dialog runs on a fresh thread of its own (COM wants a single-threaded apartment, the
//! portal a runtime of its own), so they are safe to call from any thread or executor.

use std::path::{Path, PathBuf};

/// Lets the person choose one folder; `start`: where the dialog opens (None: the system's
/// choice). None if cancelled or there is no dialog on this system.
pub fn pick_folder(title: &str, start: Option<&Path>) -> Option<PathBuf> {
    let req = Request { title: title.to_string(), start: start.map(Path::to_path_buf), directory: true, multiple: false, filters: Vec::new() };
    run(req).into_iter().next()
}

/// Lets the person choose files: one, or several if `multiple`. `filters`: (label, extensions
/// without the dot), e.g. `&[("Bilder", &["png", "jpg", "jpeg"])]`; the first is preselected;
/// empty: any file. Returns nothing if cancelled or there is no dialog on this system.
pub fn pick_files(title: &str, filters: &[(&str, &[&str])], multiple: bool) -> Vec<PathBuf> {
    let filters = filters.iter().map(|(label, exts)| (label.to_string(), exts.iter().map(|e| e.trim_start_matches('.').to_string()).collect())).collect();
    run(Request { title: title.to_string(), start: None, directory: false, multiple, filters })
}

/// Runs a blocking call (one of the dialogs) on a thread of its own and waits for it without
/// blocking an executor: for `Task::perform`.
pub async fn off_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.await.expect("the dialog thread answers")
}

/// What to ask for (owned: it goes to the dialog's thread).
#[derive(Debug, Clone)]
struct Request {
    title: String,
    start: Option<PathBuf>,
    directory: bool,
    multiple: bool,
    filters: Vec<(String, Vec<String>)>,
}

/// How one way of asking went.
#[derive(Debug, PartialEq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
enum Outcome {
    Picked(Vec<PathBuf>),
    Cancelled,
    /// This way isn't there (no portal, no such program): try the next.
    Unavailable,
}

fn run(req: Request) -> Vec<PathBuf> {
    if cfg!(any(target_os = "ios", target_os = "android")) {
        return Vec::new();
    }
    let picked = std::thread::Builder::new().name("n0te-dialog".into()).spawn(move || ask(&req)).ok().and_then(|h| h.join().ok()).unwrap_or_default();
    n0te_platform::diag::log("ui", format!("Dateiauswahl: {} gewählt", picked.len()));
    picked
}

#[cfg(windows)]
fn ask(req: &Request) -> Vec<PathBuf> {
    match win::ask(req) {
        Ok(v) => v,
        Err(e) => {
            n0te_platform::diag::error("ui", format!("Dateiauswahl: {e}"));
            Vec::new()
        }
    }
}

#[cfg(target_os = "linux")]
fn ask(req: &Request) -> Vec<PathBuf> {
    for way in [linux::portal, linux::zenity, linux::kdialog] {
        match way(req) {
            Outcome::Picked(v) => return v,
            Outcome::Cancelled => return Vec::new(),
            Outcome::Unavailable => {}
        }
    }
    Vec::new()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn ask(_req: &Request) -> Vec<PathBuf> {
    Vec::new()
}

/// The extension patterns of a filter (`*.png`, and `*.PNG` for case-sensitive file systems).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn globs(exts: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for e in exts {
        for v in [e.to_lowercase(), e.to_uppercase()] {
            let g = format!("*.{v}");
            if !out.contains(&g) {
                out.push(g);
            }
        }
    }
    out
}

/// `zenity`'s arguments for `req`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn zenity_args(req: &Request) -> Vec<String> {
    let mut a = vec!["--file-selection".to_string(), format!("--title={}", req.title)];
    if req.directory {
        a.push("--directory".into());
    }
    if req.multiple {
        a.push("--multiple".into());
        a.push("--separator=\n".into());
    }
    if let Some(s) = &req.start {
        // A trailing slash: open inside the folder, not with it selected in its parent.
        a.push(format!("--filename={}/", s.display().to_string().trim_end_matches('/')));
    }
    for (label, exts) in &req.filters {
        a.push(format!("--file-filter={label} | {}", globs(exts).join(" ")));
    }
    a
}

/// `kdialog`'s arguments for `req`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn kdialog_args(req: &Request) -> Vec<String> {
    let mut a = vec!["--title".to_string(), req.title.clone()];
    let start = req.start.as_ref().map(|s| s.display().to_string()).unwrap_or_else(|| ".".into());
    if req.directory {
        a.push("--getexistingdirectory".into());
        a.push(start);
    } else {
        if req.multiple {
            a.push("--multiple".into());
            a.push("--separate-output".into());
        }
        a.push("--getopenfilename".into());
        a.push(start);
        if !req.filters.is_empty() {
            a.push(req.filters.iter().map(|(label, exts)| format!("{label} ({})", globs(exts).join(" "))).collect::<Vec<_>>().join("\n"));
        }
    }
    a
}

/// The paths a dialog program printed (one per line).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn printed_paths(out: &[u8]) -> Vec<PathBuf> {
    String::from_utf8_lossy(out).lines().map(str::trim_end).filter(|l| !l.is_empty()).map(PathBuf::from).collect()
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{Outcome, Request};
    use std::process::Command;

    /// The desktop portal's file chooser (D-Bus, on a runtime of its own).
    pub fn portal(req: &Request) -> Outcome {
        use ashpd::desktop::file_chooser::{FileFilter, SelectedFiles};
        let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return Outcome::Unavailable };
        rt.block_on(async {
            let mut ask = SelectedFiles::open_file().title(req.title.as_str()).modal(true).multiple(req.multiple).directory(req.directory);
            for (label, exts) in &req.filters {
                let mut f = FileFilter::new(label);
                for g in super::globs(exts) {
                    f = f.glob(&g);
                }
                ask = ask.filter(f);
            }
            if let Some(s) = &req.start {
                ask = match ask.current_folder(s) {
                    Ok(a) => a,
                    Err(_) => return Outcome::Unavailable,
                };
            }
            let request = match ask.send().await {
                Ok(r) => r,
                Err(e) => {
                    n0te_platform::diag::log("ui", format!("Dateiauswahl: kein Portal ({e})"));
                    return Outcome::Unavailable;
                }
            };
            match request.response() {
                Ok(files) => Outcome::Picked(files.uris().iter().filter_map(|u| crate::file_arg(std::ffi::OsStr::new(u.as_str()))).collect()),
                // Cancelled, or closed some other way: never a second dialog after that.
                Err(ashpd::Error::Response(_)) => Outcome::Cancelled,
                Err(e) => {
                    n0te_platform::diag::log("ui", format!("Dateiauswahl: Portal antwortet nicht ({e})"));
                    Outcome::Unavailable
                }
            }
        })
    }

    fn program(name: &str, args: Vec<String>) -> Outcome {
        match Command::new(name).args(args).output() {
            Err(_) => Outcome::Unavailable,
            Ok(out) => match out.status.code() {
                Some(0) => Outcome::Picked(super::printed_paths(&out.stdout)),
                Some(1) => Outcome::Cancelled,
                _ => Outcome::Unavailable,
            },
        }
    }

    pub fn zenity(req: &Request) -> Outcome {
        program("zenity", super::zenity_args(req))
    }

    pub fn kdialog(req: &Request) -> Outcome {
        program("kdialog", super::kdialog_args(req))
    }
}

#[cfg(windows)]
mod win {
    use super::Request;
    use std::path::PathBuf;
    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx};
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    use windows::core::{HSTRING, PCWSTR};

    /// n0te's window if it is in front (the dialog then stays in front of it, modal).
    fn owner() -> Option<HWND> {
        unsafe {
            let w = GetForegroundWindow();
            let mut pid = 0u32;
            GetWindowThreadProcessId(w, Some(&mut pid as *mut u32));
            (!w.is_invalid() && pid == std::process::id()).then_some(w)
        }
    }

    fn path_of(item: &IShellItem) -> windows::core::Result<PathBuf> {
        unsafe {
            let p = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let s = p.to_string();
            CoTaskMemFree(Some(p.0 as *const _));
            Ok(PathBuf::from(s.map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?))
        }
    }

    pub fn ask(req: &Request) -> windows::core::Result<Vec<PathBuf>> {
        unsafe {
            let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            let r = (|| -> windows::core::Result<Vec<PathBuf>> {
                let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
                let mut opts = dialog.GetOptions()? | FOS_FORCEFILESYSTEM;
                if req.directory {
                    opts |= FOS_PICKFOLDERS;
                } else if req.multiple {
                    opts |= FOS_ALLOWMULTISELECT;
                }
                dialog.SetOptions(opts)?;
                dialog.SetTitle(&HSTRING::from(req.title.as_str()))?;
                // The filter texts must live until the dialog is gone.
                let texts: Vec<(HSTRING, HSTRING)> = req
                    .filters
                    .iter()
                    .map(|(label, exts)| (HSTRING::from(label.as_str()), HSTRING::from(exts.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";"))))
                    .collect();
                if !texts.is_empty() {
                    let specs: Vec<COMDLG_FILTERSPEC> = texts.iter().map(|(n, s)| COMDLG_FILTERSPEC { pszName: PCWSTR(n.as_ptr()), pszSpec: PCWSTR(s.as_ptr()) }).collect();
                    dialog.SetFileTypes(&specs)?;
                }
                if let Some(start) = &req.start
                    && let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(start.as_os_str()), None::<&IBindCtx>)
                {
                    dialog.SetFolder(&item)?;
                }
                if let Err(e) = dialog.Show(owner()) {
                    if e.code() == ERROR_CANCELLED.to_hresult() {
                        return Ok(Vec::new());
                    }
                    return Err(e);
                }
                if req.multiple && !req.directory {
                    let items = dialog.GetResults()?;
                    let mut out = Vec::new();
                    for i in 0..items.GetCount()? {
                        out.push(path_of(&items.GetItemAt(i)?)?);
                    }
                    Ok(out)
                } else {
                    Ok(vec![path_of(&dialog.GetResult()?)?])
                }
            })();
            if init.is_ok() {
                CoUninitialize();
            }
            r
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(directory: bool, multiple: bool) -> Request {
        Request { title: "Ordner wählen".into(), start: Some(PathBuf::from("/home/anna/Dokumente/")), directory, multiple, filters: vec![("Bilder".into(), vec!["png".into(), "JPG".into()])] }
    }

    #[test]
    fn zenity_and_kdialog_get_what_was_asked_for() {
        let z = zenity_args(&req(true, false));
        assert!(z.contains(&"--directory".to_string()) && z.contains(&"--title=Ordner wählen".to_string()), "{z:?}");
        assert!(z.contains(&"--filename=/home/anna/Dokumente/".to_string()), "opens inside the folder: {z:?}");
        let z = zenity_args(&req(false, true));
        assert!(z.contains(&"--multiple".to_string()) && !z.contains(&"--directory".to_string()));
        assert!(z.contains(&"--file-filter=Bilder | *.png *.PNG *.jpg *.JPG".to_string()), "{z:?}");
        let k = kdialog_args(&req(true, false));
        assert_eq!(k, ["--title", "Ordner wählen", "--getexistingdirectory", "/home/anna/Dokumente/"]);
        let k = kdialog_args(&req(false, true));
        assert!(k.contains(&"--separate-output".to_string()) && k.last().unwrap() == "Bilder (*.png *.PNG *.jpg *.JPG)", "{k:?}");
    }

    #[test]
    fn printed_paths_are_one_per_line() {
        assert_eq!(printed_paths(b"/a/b c\n/d\n\n"), vec![PathBuf::from("/a/b c"), PathBuf::from("/d")]);
        assert!(printed_paths(b"").is_empty());
    }

    #[test]
    fn filters_lose_their_dots() {
        // pick_files takes extensions with or without the dot; the arguments never double it.
        let filters: Vec<(String, Vec<String>)> = [("PDF", &[".pdf"][..])].iter().map(|(l, e)| (l.to_string(), e.iter().map(|x| x.trim_start_matches('.').to_string()).collect())).collect();
        assert_eq!(globs(&filters[0].1), vec!["*.pdf", "*.PDF"]);
    }
}
