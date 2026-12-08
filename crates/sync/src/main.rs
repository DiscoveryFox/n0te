//! `n0te-sync` — keeps the laptop's n0te library in sync with paired devices and guests.
//!
//!   n0te-sync                         run the service (systemd user unit n0te-sync.service)
//!   n0te-sync pair-code               code for pairing a device (tablet: paste it in n0te)
//!   n0te-sync accept <code>           pair with the device that made <code>
//!   n0te-sync devices | status
//!   n0te-sync invite <notebook> [--rw] [--days N] [--approve] [--single] [--pin P]
//!                                     guest link (read-only unless --rw)
//!   n0te-sync invites | revoke <invite-id>
//!   n0te-sync set-role <invite> read|write | set-expiry <invite> <days|0>
//!   n0te-sync set-options <invite> [--approve] [--single] | set-pin <invite> <pin|off>
//!   n0te-sync admit <device> | deny <device>         let a waiting guest in / turn it away
//!   n0te-sync remove-guest <device> | allow-again <invite> <device>
//!   n0te-sync lead <notebook> on|off [device]       guests (all or one) follow this view
//!   n0te-sync join <link> [--pin P] | leave <invite-id>
//!   n0te-sync remove-device <id>
//!   n0te-sync history <notebook> | restore <notebook> <unix-seconds> | checkpoint
//!   n0te-sync autostart on|off|status     start the service at login (Windows)
//!
//! With the service running, commands go to it over a local socket
//! (`$XDG_RUNTIME_DIR/n0te-sync.sock`; Windows: a named pipe of this user); otherwise they
//! start a short-lived engine.
//! Library: `$N0TE_LIBRARY`, else `$XDG_DATA_HOME/n0te` (~/.local/share/n0te; Windows: %APPDATA%\n0te).
// Windows: no console window for the service (started at login or by the apps); commands
// typed in a terminal borrow its console (`n0te_platform::attach_parent_console`).
#![cfg_attr(windows, windows_subsystem = "windows")]

use n0te_sync::service;

fn main() {
    // A panic goes to the log file too (on Windows the service has no console; elsewhere the
    // usual panic output reaches the journal).
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        service::log_file(&format!("n0te-sync {} panicked: {info}\n{}", env!("CARGO_PKG_VERSION"), std::backtrace::Backtrace::force_capture()));
        previous(info);
    }));
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `n0te-sync run` too: its log then shows in the terminal it was typed in.
    if !args.is_empty() {
        n0te_platform::attach_parent_console();
    }
    let code = match args.first().map(String::as_str) {
        None | Some("run") => service::service().map(|_| 0),
        Some("help" | "-h" | "--help") => {
            println!("{}", include_str!("main.rs").lines().take_while(|l| l.starts_with("//!")).map(|l| l.trim_start_matches("//!").trim_start_matches(' ')).collect::<Vec<_>>().join("\n"));
            Ok(0)
        }
        Some("autostart") => service::autostart(args.get(1).map(String::as_str)),
        Some(_) => service::client(&args),
    };
    match code {
        Ok(c) => std::process::exit(c),
        Err(e) => {
            eprintln!("n0te-sync: {e}");
            std::process::exit(1);
        }
    }
}
