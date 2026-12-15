//! `n0te [notebook.n0te]` — n0te Laptop: opens the library; a `.n0te` file is imported (merged)
//! and opened. On Windows this binary ships as n0te-laptop.exe.
#![cfg_attr(windows, windows_subsystem = "windows")]
fn main() -> iced::Result {
    n0te_desktop::crash::install("n0te Laptop");
    n0te_platform::diag::init(None, "laptop");
    // A downloaded update installs before the window opens (the installer starts us again).
    if n0te_desktop::updater::apply_pending("laptop") {
        return Ok(());
    }
    let arg = std::env::args_os().nth(1);
    if let Some(link) = arg.as_ref().and_then(|a| a.to_str()) {
        // An invite link while n0te runs: that window takes it (no second one).
        if n0te_desktop::handover::hand_over(n0te_desktop::Mode::Laptop, link) {
            return Ok(());
        }
        n0te_desktop::set_start_link(link);
    }
    let import = arg.and_then(|a| n0te_desktop::file_arg(&a)).filter(|p| p.extension().is_some_and(|x| x == "n0te"));
    // A .n0te file double-clicked while n0te runs: that window takes it in (no second one).
    if import.as_ref().is_some_and(|p| n0te_desktop::handover::hand_over_file(n0te_desktop::Mode::Laptop, p)) {
        return Ok(());
    }
    n0te_desktop::run(import)
}
