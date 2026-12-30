//! SETTINGS › Cloud & Backup: Google Drive, OneDrive and folders (iCloud Drive on the iPad):
//! connecting (sign in once, in the browser), the recovery code, per account whether it syncs,
//! how often it backs up and how long backups stay, the backups with every way of restoring.
//! And SETTINGS › Diagnose › Testmodus: the detailed record to share when something goes wrong.
//!
//! Everything goes to the sync service as `cloud …` commands (JSON); the cloud itself runs
//! there (n0te-cloud inside the engine). Requests run in the background: the window never
//! waits for a provider.

use std::path::PathBuf;
use std::time::Duration;

use iced::widget::{Column, Space, button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length, Task};
use serde_json::Value;

use crate::app::{App, Message};
use crate::i18n::{tr, trf};
use crate::settings_ui::{caption, card, choices, note, toggle};
use crate::theme::{self, p};
use crate::ui::{self, Kind};

/// What the screen keeps between messages.
#[derive(Debug, Default)]
pub struct State {
    pub status: Option<Value>,
    pub error: Option<String>,
    /// The account whose backups are listed, and the list.
    pub backups: Option<(String, Vec<Value>)>,
    pub loading_backups: bool,
    /// The backup whose notebooks are shown.
    pub open_backup: Option<String>,
    /// The recovery code typed (to open a locked account).
    pub code: String,
    /// The folder typed (computers).
    pub folder: String,
    /// Folders other programs keep in a cloud, offered with one tap (found once, off the UI
    /// thread: a drive letter of a sleeping network drive may take a moment).
    pub suggestions: Option<Vec<(String, PathBuf)>>,
    /// A recovery code shown on request: (account, code).
    pub shown_code: Option<(String, String)>,
    /// A step that needs a second tap.
    pub confirm: Option<Confirm>,
    /// Switching protection on, before anything happens: the account, and whether the user
    /// ticked "Ich habe verstanden …".
    pub consent: Option<(String, bool)>,
    /// Test mode: what the record holds.
    pub diag: Option<Value>,
    /// Where the last shared record went.
    pub diag_file: Option<PathBuf>,
    /// How long test mode stays on when switched on (minutes; 0: until switched off; None:
    /// the default, an hour).
    pub diag_minutes: Option<u64>,
    /// The last five minutes reminded of (minutes since test mode went on).
    pub diag_reminded: u64,
    /// "Testmodus läuft seit …" or "… ist abgelaufen", over every screen until closed.
    pub diag_banner: Option<DiagBanner>,
}

/// What the test mode banner says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DiagBanner {
    /// On for this many minutes.
    Reminder(u64),
    /// Its time ran out: it is off.
    Expired,
}

/// Test mode's time limit unless chosen otherwise (minutes).
pub const DIAG_DEFAULT_MINUTES: u64 = 60;

#[derive(Debug, Clone, PartialEq)]
pub enum Confirm {
    Disconnect(String),
    Wipe(String),
    DeleteBackup(String, String),
    /// account, backup, notebook (None: all), "copy" | "merge" | "revert"
    Restore(String, String, Option<String>, &'static str),
    /// Protection off (the notes become readable to whoever has the account).
    ProtectOff(String),
}

#[derive(Debug, Clone)]
pub enum Msg {
    Refresh,
    Got(Result<Value, String>),
    /// A cloud command (its result refreshes the status).
    Do(Vec<String>),
    Done(Result<Value, String>),
    Connect(&'static str),
    Connected(Result<Value, String>),
    FolderInput(String),
    ConnectFolder,
    PickFolder,
    /// The system's folder dialog answered (None: cancelled).
    FolderPicked(Option<PathBuf>),
    /// A folder to connect (a suggestion).
    ConnectPath(PathBuf),
    Suggested(Vec<(String, PathBuf)>),
    Code(String),
    Unlock(String),
    ShowCode(String),
    GotCode(String, Result<Value, String>),
    HideCode,
    Backups(String),
    GotBackups(String, Result<Value, String>),
    CloseBackups,
    OpenBackup(Option<String>),
    Ask(Confirm),
    Cancel,
    Confirmed,
    Copy(String),
    /// The recovery code was offered (account): set it up, or not now.
    CodeOffer(String, bool),
    // Protection with a recovery code: consent, the new code, go (or not).
    ProtectAsk(String),
    ProtectConsent(bool),
    ProtectBack,
    ProtectPrepare(String),
    Prepared(String, Result<Value, String>),
    ProtectGo(String),
    ProtectCancel(String),
    // Test mode.
    DiagRefresh,
    DiagToggle(bool),
    DiagShare,
    DiagShared(Result<PathBuf, String>),
    DiagClear,
    /// How long test mode stays on (0: until switched off).
    DiagMinutes(u64),
    DiagBannerClose,
    /// The chip: to SETTINGS › Diagnose.
    DiagOpen,
}

fn msg(m: Msg) -> Message {
    Message::Cloud(m)
}

/// A cloud command in the background. Providers can be slow (listing backups reads them): a
/// minute before giving up.
fn cloud(args: Vec<String>, done: fn(Result<Value, String>) -> Msg) -> Task<Message> {
    Task::perform(
        async move {
            let mut full = vec!["cloud".to_string()];
            full.extend(args);
            let refs: Vec<&str> = full.iter().map(String::as_str).collect();
            crate::live::request_within(&refs, Duration::from_secs(60)).and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| e.to_string()))
        },
        move |r| msg(done(r)),
    )
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// Asks for the status (on opening the section, and whenever the service says it changed).
pub fn refresh() -> Task<Message> {
    cloud(args(&["status"]), Msg::Got)
}

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    let st = &mut app.cloud;
    match m {
        Msg::Refresh => return refresh(),
        Msg::Got(r) => match r {
            Ok(v) => {
                st.status = Some(v);
                st.error = None;
                if st.suggestions.is_none() && !crate::ios::supported() {
                    st.suggestions = Some(Vec::new());
                    return Task::perform(crate::dialogs::off_thread(cloud_folders), |v| msg(Msg::Suggested(v)));
                }
            }
            Err(e) => st.error = Some(e),
        },
        Msg::Suggested(v) => st.suggestions = Some(v),
        Msg::Do(a) => return cloud(a, Msg::Done),
        Msg::Done(r) => {
            if let Err(e) = r {
                st.error = Some(e);
            }
            return refresh();
        }
        Msg::Connect(kind) => return cloud(args(&["connect", kind]), Msg::Connected),
        Msg::Connected(r) => {
            match r {
                Ok(v) => {
                    if let Some(url) = v["url"].as_str() {
                        open_sign_in(url);
                    }
                    st.error = None;
                }
                Err(e) => st.error = Some(e),
            }
            return refresh();
        }
        Msg::FolderInput(s) => st.folder = s,
        Msg::ConnectFolder => {
            let f = st.folder.trim().to_string();
            if f.is_empty() {
                return Task::none();
            }
            st.folder.clear();
            return cloud(vec!["connect".into(), "folder".into(), f], Msg::Done);
        }
        Msg::PickFolder => {
            if crate::ios::supported() {
                crate::ios::pick_folder();
            } else {
                let title = tr("Ordner für n0te wählen").to_string();
                return Task::perform(crate::dialogs::off_thread(move || crate::dialogs::pick_folder(&title, n0te_platform::paths::home().as_deref())), |p| msg(Msg::FolderPicked(p)));
            }
        }
        Msg::FolderPicked(None) => {}
        Msg::FolderPicked(Some(p)) | Msg::ConnectPath(p) => return cloud(vec!["connect".into(), "folder".into(), p.to_string_lossy().into_owned()], Msg::Done),
        Msg::Code(s) => st.code = s,
        Msg::Unlock(id) => {
            let code = std::mem::take(&mut st.code);
            return cloud(vec!["unlock".into(), id, code], Msg::Done);
        }
        Msg::ShowCode(id) => {
            let id2 = id.clone();
            return Task::perform(
                async move { crate::live::request_within(&["cloud", "recovery-code", &id2], Duration::from_secs(10)).and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| e.to_string())) },
                move |r| msg(Msg::GotCode(id.clone(), r)),
            );
        }
        Msg::GotCode(id, r) => match r {
            Ok(v) => st.shown_code = v["code"].as_str().filter(|c| !c.is_empty()).map(|c| (id, c.to_string())),
            Err(e) => st.error = Some(e),
        },
        Msg::HideCode => st.shown_code = None,
        Msg::Backups(id) => {
            st.loading_backups = true;
            st.open_backup = None;
            st.backups = Some((id.clone(), Vec::new()));
            let id2 = id.clone();
            return Task::perform(
                async move { crate::live::request_within(&["cloud", "backups", &id2], Duration::from_secs(120)).and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| e.to_string())) },
                move |r| msg(Msg::GotBackups(id.clone(), r)),
            );
        }
        Msg::GotBackups(id, r) => {
            st.loading_backups = false;
            match r {
                Ok(v) => st.backups = Some((id, v["backups"].as_array().cloned().unwrap_or_default())),
                Err(e) => st.error = Some(e),
            }
        }
        Msg::CloseBackups => {
            st.backups = None;
            st.open_backup = None;
        }
        Msg::OpenBackup(f) => st.open_backup = f,
        Msg::Ask(c) => st.confirm = Some(c),
        Msg::Cancel => st.confirm = None,
        Msg::Confirmed => {
            let Some(c) = st.confirm.take() else { return Task::none() };
            return match c {
                Confirm::Disconnect(id) => {
                    st.backups = None;
                    cloud(vec!["disconnect".into(), id], Msg::Done)
                }
                Confirm::Wipe(id) => {
                    st.backups = None;
                    cloud(vec!["wipe".into(), id], Msg::Done)
                }
                Confirm::DeleteBackup(id, file) => {
                    if let Some((_, list)) = &mut st.backups {
                        list.retain(|b| b["file"].as_str() != Some(file.as_str()));
                    }
                    st.open_backup = None;
                    cloud(vec!["delete-backup".into(), id, file], Msg::Done)
                }
                Confirm::Restore(id, file, nb, mode) => cloud(vec!["restore".into(), id, file, nb.unwrap_or_else(|| "*".into()), mode.into()], Msg::Done),
                Confirm::ProtectOff(id) => {
                    st.shown_code = None;
                    cloud(vec!["protect".into(), id, "off".into()], Msg::Done)
                }
            };
        }
        Msg::ProtectAsk(id) => {
            st.confirm = None;
            st.consent = Some((id, false));
        }
        Msg::CodeOffer(id, yes) => {
            if yes {
                st.consent = Some((id.clone(), false));
            }
            return cloud(vec!["code-later".into(), id], Msg::Done);
        }
        Msg::ProtectConsent(on) => {
            if let Some(c) = st.consent.as_mut() {
                c.1 = on;
            }
        }
        Msg::ProtectBack => st.consent = None,
        Msg::ProtectPrepare(id) => {
            st.consent = None;
            let id2 = id.clone();
            return Task::perform(
                async move { crate::live::request_within(&["cloud", "protect", &id2, "prepare"], Duration::from_secs(20)).and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| e.to_string())) },
                move |r| msg(Msg::Prepared(id.clone(), r)),
            );
        }
        Msg::Prepared(id, r) => {
            match r {
                Ok(v) => st.shown_code = v["code"].as_str().filter(|c| !c.is_empty()).map(|c| (id, c.to_string())),
                Err(e) => st.error = Some(e),
            }
            return refresh();
        }
        Msg::ProtectGo(id) => {
            st.shown_code = None;
            return cloud(vec!["protect".into(), id, "on".into()], Msg::Done);
        }
        Msg::ProtectCancel(id) => {
            st.shown_code = None;
            return cloud(vec!["protect".into(), id, "cancel".into()], Msg::Done);
        }
        Msg::Copy(s) => return Task::done(Message::CopyText(s)),
        Msg::DiagRefresh => {
            let (events, frames, bytes) = n0te_platform::diag::summary();
            st.diag = Some(serde_json::json!({ "on": n0te_platform::diag::enabled(), "events": events, "frames": frames, "bytes": bytes }));
        }
        Msg::DiagToggle(on) => {
            let minutes = st.diag_minutes.unwrap_or(DIAG_DEFAULT_MINUTES);
            if let Err(e) = n0te_platform::diag::set_enabled_for(on, minutes) {
                st.error = Some(e.to_string());
            }
            st.diag_reminded = 0;
            st.diag_banner = None;
            // The service records too (same folder on computers; inside the app on the iPad).
            let _ = crate::live::request(&["diag", if on { "on" } else { "off" }, &minutes.to_string()]);
            return Task::done(msg(Msg::DiagRefresh));
        }
        Msg::DiagMinutes(m) => {
            st.diag_minutes = Some(m);
            // On already: the new limit counts from now.
            if n0te_platform::diag::enabled() {
                let _ = n0te_platform::diag::set_enabled_for(true, m);
            }
        }
        Msg::DiagBannerClose => st.diag_banner = None,
        Msg::DiagOpen => {
            st.diag_banner = None;
            return Task::batch([Task::done(Message::ShowSettings(true)), Task::done(Message::SettingsUi(crate::settings_ui::Msg::Goto("test_mode")))]);
        }
        Msg::DiagShare => {
            st.diag_banner = None;
            n0te_platform::diag::log("diag", "Protokoll wird geteilt");
            return Task::perform(async { export_record() }, |r| msg(Msg::DiagShared(r)));
        }
        Msg::DiagShared(r) => match r {
            Ok(path) => {
                let shown = crate::app::shown_path(&path);
                st.diag_file = Some(path.clone());
                if crate::ios::supported() {
                    // The share sheet: WhatsApp, Mail, AirDrop, save to Files.
                    let _ = crate::ios::open(path.as_os_str());
                } else if let Some(dir) = path.parent() {
                    let _ = n0te_platform::open_path(dir);
                }
                app.say(trf("Protokoll gespeichert: {}", &[&shown]));
            }
            Err(e) => app.cloud.error = Some(e),
        },
        Msg::DiagClear => {
            let _ = n0te_platform::diag::clear();
            return Task::done(msg(Msg::DiagRefresh));
        }
    }
    Task::none()
}

/// The sign-in page: the browser on computers, the sign-in sheet on the iPad.
fn open_sign_in(url: &str) {
    if crate::ios::supported() {
        crate::ios::sign_in(url);
    } else {
        let _ = n0te_platform::open_path(url);
    }
}

/// The record as a zip in Downloads (with the service's view of sync and cloud, and the crash
/// reports).
fn export_record() -> Result<PathBuf, String> {
    let mut extra: Vec<(String, Vec<u8>)> = Vec::new();
    extra.push(("geraet.txt".into(), format!("{} {}\n{} {}\n", crate::app_name(), crate::updater::VERSION, std::env::consts::OS, std::env::consts::ARCH).into_bytes()));
    if let Ok(s) = crate::live::request_within(&["status"], Duration::from_secs(5)) {
        extra.push(("sync-status.txt".into(), s.into_bytes()));
    }
    if let Ok(s) = crate::live::request_within(&["cloud", "status"], Duration::from_secs(5)) {
        extra.push(("cloud-status.json".into(), redact(&s).into_bytes()));
    }
    if let Ok(rd) = std::fs::read_dir(crate::crash::dir()) {
        for e in rd.flatten() {
            if let Ok(b) = std::fs::read(e.path()) {
                extra.push((format!("absturz/{}", e.file_name().to_string_lossy()), b));
            }
        }
    }
    let log = n0te_platform::paths::runtime_dir().join("n0te-sync.log");
    if let Ok(b) = std::fs::read(&log) {
        extra.push(("n0te-sync.log".into(), b));
    }
    let dir = n0te_platform::paths::downloads().unwrap_or_else(n0te_platform::paths::cache_dir);
    n0te_platform::diag::export(&dir, &extra).map_err(|e| e.to_string())
}

// --- folders other programs keep in the cloud ------------------------------------------------

/// Folders on this computer that another program keeps in a cloud (OneDrive, Google Drive for
/// desktop, iCloud for Windows, Nextcloud, Dropbox): (name, folder), offered with one tap.
pub fn cloud_folders() -> Vec<(String, PathBuf)> {
    let home = n0te_platform::paths::home();
    let drives: Vec<PathBuf> = if cfg!(windows) { ('C'..='Z').map(|d| PathBuf::from(format!("{d}:\\"))).collect() } else { Vec::new() };
    cloud_folders_in(&|k| std::env::var(k).ok().filter(|v| !v.is_empty()), home.as_deref(), &drives, &|p| p.is_dir(), &|p| std::fs::read_to_string(p).ok())
}

/// [`cloud_folders`] with the environment, home, drive roots and file system given (tests).
pub fn cloud_folders_in(env: &dyn Fn(&str) -> Option<String>, home: Option<&std::path::Path>, drives: &[PathBuf], is_dir: &dyn Fn(&std::path::Path) -> bool, read: &dyn Fn(&std::path::Path) -> Option<String>) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    let mut add = |name: &str, p: PathBuf| {
        if is_dir(&p) && !out.iter().any(|(_, q)| *q == p) {
            out.push((name.to_string(), p));
        }
    };
    // OneDrive sets these for the signed-in accounts (Windows).
    if let Some(p) = env("OneDriveConsumer").or_else(|| env("OneDrive")) {
        add("OneDrive", PathBuf::from(p));
    }
    if let Some(p) = env("OneDriveCommercial") {
        add(tr("OneDrive (Arbeit oder Schule)"), PathBuf::from(p));
    }
    // Google Drive for desktop: a drive of its own (G: mostly) with "My Drive" in it.
    for d in drives {
        for name in ["My Drive", "Meine Ablage"] {
            add("Google Drive", d.join(name));
        }
    }
    if let Some(h) = home {
        add("OneDrive", h.join("OneDrive"));
        for name in ["Google Drive", "GoogleDrive", "My Drive"] {
            add("Google Drive", h.join(name));
        }
        add("iCloud Drive", h.join("iCloudDrive"));
        add("Nextcloud", h.join("Nextcloud"));
    }
    // Dropbox says where its folders are in info.json.
    let infos: Vec<PathBuf> = [env("APPDATA").map(|a| PathBuf::from(a).join("Dropbox")), env("LOCALAPPDATA").map(|a| PathBuf::from(a).join("Dropbox")), home.map(|h| h.join(".dropbox"))].into_iter().flatten().map(|d| d.join("info.json")).collect();
    for info in infos {
        let Some(v) = read(&info).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
        for (kind, name) in [("personal", "Dropbox"), ("business", tr("Dropbox (Arbeit)"))] {
            if let Some(p) = v[kind]["path"].as_str() {
                add(name, PathBuf::from(p));
            }
        }
    }
    if let Some(h) = home {
        add("Dropbox", h.join("Dropbox"));
    }
    out
}

/// No e-mail addresses or folder paths in a shared record.
fn redact(json: &str) -> String {
    let Ok(mut v) = serde_json::from_str::<Value>(json) else { return String::new() };
    if let Some(list) = v["accounts"].as_array_mut() {
        for a in list {
            for k in ["label", "path"] {
                if let Some(s) = a[k].as_str() {
                    let masked = match s.split_once('@') {
                        Some((u, d)) => format!("{}…@{d}", u.chars().next().unwrap_or('?')),
                        None => "…".into(),
                    };
                    a[k] = Value::String(masked);
                }
            }
        }
    }
    v.to_string()
}

// --- view ----------------------------------------------------------------------------------

fn size(bytes: u64) -> String {
    let b = bytes as f32;
    if b >= 1e9 {
        format!("{} GB", crate::i18n::number(b / 1e9, 1))
    } else if b >= 1e6 {
        format!("{} MB", crate::i18n::number(b / 1e6, 1))
    } else {
        format!("{} KB", crate::i18n::number((b / 1e3).max(1.0), 0))
    }
}

fn when(t: u64) -> String {
    if t == 0 { tr("noch nie").to_string() } else { n0te_platform::local_time(t) }
}

fn state_text(state: &str) -> &'static str {
    match state {
        "ok" => tr("verbunden"),
        "busy" => tr("arbeitet …"),
        "error" => tr("Fehler"),
        "locked" => tr("gesperrt"),
        "login" => tr("Anmeldung nötig"),
        "replaced" => tr("ersetzt"),
        _ => tr("verbindet …"),
    }
}

/// SETTINGS › Cloud & Backup.
pub fn view(app: &App) -> Vec<Element<'_, Message>> {
    let st = &app.cloud;
    let mut out: Vec<Element<'_, Message>> = Vec::new();
    if app.sync.is_none() && st.status.is_none() {
        out.push(card(tr("Cloud & Backup"), None, container(text(crate::live::service_hint()).size(13).color(p().accent)).padding([10, 16])));
        return out;
    }
    let Some(s) = &st.status else {
        out.push(card(tr("Cloud & Backup"), None, container(note(st.error.clone().unwrap_or_else(|| tr("Lädt …").into()))).padding([10, 16])));
        return out;
    };
    if let Some(c) = &st.confirm {
        out.push(confirm_view(c, s));
    }
    let accounts = s["accounts"].as_array().cloned().unwrap_or_default();
    for a in &accounts {
        out.push(account_view(app, a));
    }
    if let Some((id, list)) = &st.backups {
        out.push(backups_view(st, id, list));
    }
    out.push(connect_view(st, s, accounts.is_empty()));
    out.push(general_view(s));
    out
}

fn account_view<'a>(app: &'a App, a: &Value) -> Element<'a, Message> {
    let st = &app.cloud;
    let id = a["id"].as_str().unwrap_or_default().to_string();
    let kind = a["kind"].as_str().unwrap_or_default().to_string();
    let state = a["state"].as_str().unwrap_or_default();
    let mut col = column![].spacing(6);
    let dot = match state {
        "ok" => p().accent,
        "busy" | "connecting" => p().text,
        _ => p().accent,
    };
    col = col.push(
        row![
            text(if state == "ok" { "●" } else { "○" }).size(14).color(dot).width(22),
            text(a["label"].as_str().unwrap_or_default().to_string()).size(15).color(p().text),
            Space::new().width(8),
            text(if state == "busy" { a["busy"].as_str().unwrap_or_default().to_string() } else { state_text(state).to_string() }).size(12).color(p().muted),
        ]
        .align_y(Alignment::Center),
    );
    if let Some(m) = a["message"].as_str().filter(|m| !m.is_empty()) {
        col = col.push(text(m.to_string()).size(12).color(if matches!(state, "error" | "login" | "locked" | "replaced") { p().accent } else { p().muted }));
    }
    let mut facts = Vec::new();
    if let Some(q) = a["quota"].as_object() {
        let (used, total) = (q["used"].as_u64().unwrap_or(0), q["total"].as_u64().unwrap_or(0));
        facts.push(if total > 0 { trf("{} von {} belegt", &[&size(used), &size(total)]) } else { trf("{} belegt", &[&size(used)]) });
    }
    if a["sync"].as_bool() == Some(true) {
        facts.push(trf("abgeglichen: {}", &[&when(a["last_pull"].as_u64().unwrap_or(0))]));
    }
    if a["backup"].as_bool() == Some(true) {
        facts.push(trf("letztes Backup: {}", &[&when(a["last_backup"].as_u64().unwrap_or(0))]));
    }
    if let Some(from) = a["shared_from"].as_str().filter(|f| !f.is_empty()) {
        facts.push(trf("übernommen von {}", &[&from]));
    }
    if !facts.is_empty() {
        col = col.push(text(facts.join(" · ")).size(12).font(theme::meta_font()).color(p().muted));
    }
    let mut body: Vec<Element<'a, Message>> = vec![container(col).padding([6, 16]).into()];

    // Locked: the recovery code opens it.
    if state == "locked" {
        body.push(
            container(
                column![
                    note(tr("Diese Cloud hat schon n0te-Daten, verschlüsselt mit einem Wiederherstellungscode. Gib ihn ein (oder koppele ein Gerät, das schon verbunden ist: es gibt den Schlüssel weiter).")),
                    row![
                        text_input(tr("Wiederherstellungscode"), &st.code).on_input(|s| msg(Msg::Code(s))).on_submit(msg(Msg::Unlock(id.clone()))).padding([10, 12]).size(14).font(theme::MONO).style(theme::field),
                        ui::btn(tr("Entsperren"), Kind::Primary).on_press_maybe((!st.code.trim().is_empty()).then(|| msg(Msg::Unlock(id.clone())))),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(8),
            )
            .padding([4, 16])
            .into(),
        );
    }
    if state == "login" && kind != "folder" {
        let k: &'static str = if kind == "google" { "google" } else { "onedrive" };
        body.push(container(ui::btn(tr("Neu anmelden"), Kind::Primary).on_press(msg(Msg::Connect(k)))).padding([4, 16]).into());
    }
    let protecting = a["protecting"].as_str().unwrap_or("").to_string();
    if protecting == "confirm" {
        // Protection on its way: the new code first; nothing is sealed before it is saved.
        let shown = st.shown_code.as_ref().filter(|(i, _)| *i == id).map(|(_, c)| c.clone());
        let mut c = column![
            text(tr("Wiederherstellungscode sichern")).size(15).color(p().accent),
            note(tr("Schreib ihn auf oder speichere ihn in deinem Passwortmanager. Verlierst du alle deine Geräte, öffnet nur dieser Code deine Cloud-Daten wieder – ohne ihn sind sie verloren. Erst wenn du ihn gesichert hast, verschlüsselt n0te alles neu.")),
        ]
        .spacing(6);
        match shown {
            Some(code) => {
                c = c.push(text(code.clone()).size(17).font(theme::MONO).color(p().text));
                c = c.push(
                    row![
                        ui::btn(tr("Kopieren"), Kind::Secondary).on_press(msg(Msg::Copy(code))),
                        ui::btn(tr("Ich habe ihn gesichert – jetzt schützen"), Kind::Primary).on_press(msg(Msg::ProtectGo(id.clone()))),
                        ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(msg(Msg::ProtectCancel(id.clone()))),
                    ]
                    .spacing(8)
                    .wrap(),
                );
            }
            None => c = c.push(row![ui::btn(tr("Code anzeigen"), Kind::Primary).on_press(msg(Msg::ShowCode(id.clone()))), ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(msg(Msg::ProtectCancel(id.clone())))].spacing(8)),
        }
        body.push(container(c).padding([8, 16]).into());
    } else if a["recovery_unconfirmed"].as_bool() == Some(true) {
        // A code made elsewhere or by an older version: it has to be put somewhere safe.
        let shown = st.shown_code.as_ref().filter(|(i, _)| *i == id).map(|(_, c)| c.clone());
        let mut c = column![
            text(tr("Wiederherstellungscode sichern")).size(15).color(p().accent),
            note(tr("Deine Notizen liegen verschlüsselt in der Cloud. Verlierst du alle Geräte, öffnet nur dieser Code sie wieder. Schreib ihn auf oder speichere ihn in deinem Passwortmanager.")),
        ]
        .spacing(6);
        match shown {
            Some(code) => {
                c = c.push(text(code.clone()).size(17).font(theme::MONO).color(p().text));
                c = c.push(row![ui::btn(tr("Kopieren"), Kind::Secondary).on_press(msg(Msg::Copy(code))), ui::btn(tr("Ich habe ihn gesichert"), Kind::Primary).on_press(msg(Msg::Do(args(&["confirm-code", &id]))))].spacing(8));
            }
            None => c = c.push(ui::btn(tr("Code anzeigen"), Kind::Primary).on_press(msg(Msg::ShowCode(id.clone())))),
        }
        body.push(container(c).padding([8, 16]).into());
    } else if let Some((_, code)) = st.shown_code.as_ref().filter(|(i, _)| *i == id) {
        body.push(
            container(column![text(code.clone()).size(17).font(theme::MONO).color(p().text), row![ui::btn(tr("Kopieren"), Kind::Secondary).on_press(msg(Msg::Copy(code.clone()))), ui::btn(tr("Ausblenden"), Kind::Quiet).on_press(msg(Msg::HideCode))].spacing(8)].spacing(6))
                .padding([8, 16])
                .into(),
        );
    }

    // Connected here just now: the recovery code, offered once. Off stays off.
    if a["suggest_code"].as_bool() == Some(true) && st.consent.as_ref().is_none_or(|(c, _)| *c != id) {
        body.push(
            container(
                column![
                    text(tr("Cloud mit einem Wiederherstellungscode schützen?")).size(15).color(p().text),
                    note(tr("Im Moment kann deine Notizen lesen, wer Zugang zu deinem Cloud-Konto hat, auch der Anbieter. Mit Wiederherstellungscode können es nur noch deine Geräte. Den Code musst du gut aufheben: Ohne ihn und ohne deine Geräte sind die Cloud-Daten verloren. Du kannst ihn auch später hier einschalten.")),
                    row![
                        ui::btn(tr("Einrichten"), Kind::Primary).on_press(msg(Msg::CodeOffer(id.clone(), true))),
                        ui::btn(tr("Nicht jetzt"), Kind::Quiet).on_press(msg(Msg::CodeOffer(id.clone(), false))),
                    ]
                    .spacing(8),
                ]
                .spacing(6),
            )
            .padding([8, 16])
            .into(),
        );
    }

    let set = |key: &str, on: bool| msg(Msg::Do(args(&["set", &id, key, if on { "on" } else { "off" }])));
    let sync = a["sync"].as_bool().unwrap_or(false);
    let backup = a["backup"].as_bool().unwrap_or(false);
    body.push(toggle(tr("Über diese Cloud synchronisieren"), Some(tr("Deine Geräte bekommen Änderungen auch, wenn sie sich nie direkt erreichen")), sync, set("sync", !sync)));
    body.push(toggle(tr("Backups"), Some(tr("Stände zum Zurückholen: nach einem verlorenen Gerät oder einem Update, das etwas kaputt gemacht hat")), backup, set("backup", !backup)));
    if backup {
        let every = a["every_h"].as_u64().unwrap_or(24);
        let every_msg = |h: &str| msg(Msg::Do(args(&["set", &id, "every_h", h])));
        body.push(container(caption(tr("Wie oft"))).padding([6, 16]).into());
        body.push(choices(vec![
            (tr("Stündlich"), every == 1, every_msg("1")),
            (tr("Alle 6 Stunden"), every == 6, every_msg("6")),
            (tr("Täglich"), every == 24, every_msg("24")),
            (tr("Wöchentlich"), every == 168, every_msg("168")),
        ]));
        let keep = a["retention"].as_str().unwrap_or("standard");
        let keep_msg = |r: &str| msg(Msg::Do(args(&["set", &id, "retention", r])));
        body.push(container(caption(tr("Wie lange aufheben"))).padding([6, 16]).into());
        body.push(choices(vec![
            (tr("Kurz (4 Wochen)"), keep == "short", keep_msg("short")),
            (tr("Normal (1 Jahr)"), keep == "standard", keep_msg("standard")),
            (tr("Lang (3 Jahre)"), keep == "long", keep_msg("long")),
            (tr("Alle behalten"), keep == "all", keep_msg("all")),
        ]));
        let on_update = a["backup_on_update"].as_bool().unwrap_or(true);
        body.push(toggle(tr("Backup vor jedem Update"), Some(tr("Nach einem Update sichert n0te den alten Stand, bevor es etwas ändert")), on_update, set("backup_on_update", !on_update)));
    }
    let blobs = a["blobs"].as_bool().unwrap_or(true);
    body.push(toggle(tr("PDFs und Bilder mit hochladen"), Some(tr("Für vollständige Backups; aus: nur deine Schrift und Seiten")), blobs, set("blobs", !blobs)));
    // Protection only with consent: on asks first (and shows the code), off asks too.
    let protected = a["protected"].as_bool().unwrap_or(false);
    let flip = if protected {
        msg(Msg::Ask(Confirm::ProtectOff(id.clone())))
    } else if protecting.is_empty() {
        msg(Msg::ProtectAsk(id.clone()))
    } else {
        msg(Msg::Refresh)
    };
    body.push(toggle(
        tr("Mit Wiederherstellungscode schützen"),
        Some(if protected {
            tr("An: Ende-zu-Ende-verschlüsselt. Lesen kann nur, wer eines deiner Geräte oder den Wiederherstellungscode hat – auch der Anbieter nicht.")
        } else {
            tr("Aus: Wer Zugang zu deinem Cloud-Konto hat (auch der Anbieter), kann die Notizen lesen. Ein neues Gerät braucht nur die Anmeldung.")
        }),
        protected || protecting == "running",
        flip,
    ));
    if let Some((_, ticked)) = st.consent.as_ref().filter(|(c, _)| *c == id && !protected) {
        let ticked = *ticked;
        body.push(
            container(
                column![
                    text(tr("Mit Wiederherstellungscode schützen?")).size(15).color(p().accent),
                    note(tr("Danach kann deine Notizen in dieser Cloud nur noch lesen, wer eines deiner Geräte oder den Wiederherstellungscode hat – auch der Anbieter nicht. Dafür verschlüsselt n0te alles in dieser Cloud mit einem neuen Schlüssel neu; das kann je nach Menge ein paar Minuten dauern.")),
                    toggle(tr("Ich habe verstanden: Ohne Wiederherstellungscode sind alle meine Cloud-Daten verloren"), None, ticked, msg(Msg::ProtectConsent(!ticked))),
                    row![
                        ui::btn(tr("Weiter: Code anzeigen"), Kind::Primary).on_press_maybe(ticked.then(|| msg(Msg::ProtectPrepare(id.clone())))),
                        ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(msg(Msg::ProtectBack)),
                    ]
                    .spacing(8),
                ]
                .spacing(8),
            )
            .padding([8, 16])
            .into(),
        );
    }
    if protecting == "running" {
        body.push(container(note(tr("Kopien im Papierkorb oder Versionsverlauf deines Cloud-Anbieters können noch eine Weile mit dem alten Schlüssel lesbar sein."))).padding([4, 16]).into());
        // Until vault.json names the new key it can still be called off (nothing changed yet).
        body.push(container(ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(msg(Msg::ProtectCancel(id.clone())))).padding([0, 16]).into());
    }
    let mut actions = row![].spacing(8).align_y(Alignment::Center);
    if !matches!(state, "locked" | "replaced") {
        actions = actions.push(ui::btn(tr("Jetzt abgleichen"), Kind::Secondary).on_press(msg(Msg::Do(args(&["sync-now", &id])))));
        actions = actions.push(ui::btn(tr("Jetzt sichern"), Kind::Primary).on_press(msg(Msg::Do(args(&["backup-now", &id, tr("Von Hand")])))));
        actions = actions.push(ui::btn(tr("Backups …"), Kind::Secondary).on_press(msg(Msg::Backups(id.clone()))));
        if protected && a["recovery_unconfirmed"].as_bool() != Some(true) {
            actions = actions.push(ui::btn(tr("Code anzeigen"), Kind::Quiet).on_press(msg(Msg::ShowCode(id.clone()))));
        }
    }
    body.push(container(actions.wrap()).padding([8, 16]).into());
    body.push(
        container(row![ui::btn(tr("Trennen"), Kind::Quiet).on_press(msg(Msg::Ask(Confirm::Disconnect(id.clone())))), ui::btn(tr("Alles in dieser Cloud löschen"), Kind::Danger).on_press(msg(Msg::Ask(Confirm::Wipe(id.clone()))))].spacing(8))
            .padding([0, 16])
            .into(),
    );
    let title = format!("{} · {}", a["provider"].as_str().unwrap_or_default(), a["label"].as_str().unwrap_or_default());
    card(&title, None, Column::with_children(body).spacing(2))
}

fn backups_view<'a>(st: &'a State, id: &str, list: &'a [Value]) -> Element<'a, Message> {
    let mut col = column![].spacing(4);
    if st.loading_backups {
        col = col.push(note(tr("Lädt die Backups …")));
    } else if list.is_empty() {
        col = col.push(note(tr("Noch keine Backups.")));
    }
    for b in list {
        let file = b["file"].as_str().unwrap_or_default().to_string();
        let open = st.open_backup.as_deref() == Some(file.as_str());
        let n = b["notebooks"].as_object().map(|m| m.len()).unwrap_or(0);
        let mut line = format!("{} · {} · {}", when(b["at"].as_u64().unwrap_or(0)), b["name"].as_str().unwrap_or_default(), trf("{} Notizbücher", &[&n]));
        if let Some(l) = b["label"].as_str().filter(|l| !l.is_empty()) {
            line.push_str(&format!(" · {l}"));
        }
        line.push_str(&format!(" · {}", size(b["bytes"].as_u64().unwrap_or(0))));
        col = col.push(
            button(row![text(if open { "▾" } else { "▸" }).size(13).color(p().muted).width(18), text(line).size(13).color(p().text), Space::new().width(Length::Fill), text(if b["manual"].as_bool() == Some(true) { tr("von Hand") } else { "" }).size(11).color(p().muted)].align_y(Alignment::Center))
                .padding([8, 12])
                .width(Length::Fill)
                .on_press(msg(Msg::OpenBackup(if open { None } else { Some(file.clone()) })))
                .style(ui::item_style(open)),
        );
        if open {
            let mut detail = column![].spacing(6).padding([4, 30]);
            detail = detail.push(note(tr("Ein Notizbuch zurückholen: als Kopie neben das jetzige, oder das jetzige auf diesen Stand setzen (auf allen Geräten).")));
            if let Some(nbs) = b["notebooks"].as_object() {
                for (nb, title) in nbs {
                    let t = title.as_str().unwrap_or_default().to_string();
                    detail = detail.push(
                        row![
                            text(if t.is_empty() { tr("(ohne Titel)").to_string() } else { t }).size(13).color(p().text).width(Length::Fill),
                            ui::btn(tr("Als Kopie"), Kind::Secondary).on_press(msg(Msg::Ask(Confirm::Restore(id.to_string(), file.clone(), Some(nb.clone()), "copy")))),
                            ui::btn(tr("Auf diesen Stand setzen"), Kind::Quiet).on_press(msg(Msg::Ask(Confirm::Restore(id.to_string(), file.clone(), Some(nb.clone()), "revert")))),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    );
                }
            }
            detail = detail.push(
                row![
                    ui::btn(tr("Alles wiederherstellen"), Kind::Primary).on_press(msg(Msg::Ask(Confirm::Restore(id.to_string(), file.clone(), None, "merge")))),
                    ui::btn(tr("Alles auf diesen Stand setzen"), Kind::Secondary).on_press(msg(Msg::Ask(Confirm::Restore(id.to_string(), file.clone(), None, "revert")))),
                    ui::btn(tr("Backup löschen"), Kind::Danger).on_press(msg(Msg::Ask(Confirm::DeleteBackup(id.to_string(), file.clone())))),
                ]
                .spacing(8)
                .wrap(),
            );
            col = col.push(detail);
        }
    }
    col = col.push(container(ui::btn(tr("Schließen"), Kind::Quiet).on_press(msg(Msg::CloseBackups))).padding([6, 0]));
    card(tr("Backups"), Some(tr("Die neuesten zuerst, von allen deinen Geräten")), container(col).padding([6, 16]))
}

fn confirm_view<'a>(c: &Confirm, s: &Value) -> Element<'a, Message> {
    let label = |id: &str| s["accounts"].as_array().and_then(|l| l.iter().find(|a| a["id"] == id)).and_then(|a| a["label"].as_str()).unwrap_or(id).to_string();
    let (question, yes): (String, &str) = match c {
        Confirm::Disconnect(id) => (trf("{} von diesem Gerät trennen? Die Daten in der Cloud bleiben.", &[&label(id)]), tr("Trennen")),
        Confirm::Wipe(id) => (trf("Alles, was n0te in {} abgelegt hat, endgültig löschen – auch alle Backups? Deine Notizen auf den Geräten bleiben.", &[&label(id)]), tr("Endgültig löschen")),
        Confirm::DeleteBackup(..) => (tr("Dieses Backup löschen?").to_string(), tr("Löschen")),
        Confirm::ProtectOff(_) => (tr("Schutz ausschalten? Dann kann jeder mit Zugang zu deinem Cloud-Konto (auch der Anbieter) deine Notizen lesen, und dein Wiederherstellungscode gilt nicht mehr.").to_string(), tr("Ausschalten")),
        Confirm::Restore(_, _, nb, mode) => (
            match (*mode, nb.is_some()) {
                ("copy", _) => tr("Das Notizbuch aus dem Backup als Kopie wiederherstellen? Das jetzige bleibt, wie es ist.").to_string(),
                ("revert", true) => tr("Das Notizbuch auf den Stand des Backups setzen? Was seitdem dazukam, verschwindet daraus, auf allen Geräten (das Backup von jetzt hält es fest).").to_string(),
                ("revert", false) => tr("Alle Notizbücher auf den Stand des Backups setzen? Was seitdem dazukam, verschwindet, auf allen Geräten.").to_string(),
                _ => tr("Alle Notizbücher aus dem Backup auf dieses Gerät holen? Fehlende kommen zurück, nichts wird gelöscht.").to_string(),
            },
            tr("Wiederherstellen"),
        ),
    };
    let danger = matches!(c, Confirm::Wipe(_) | Confirm::DeleteBackup(..) | Confirm::Restore(_, _, _, "revert") | Confirm::ProtectOff(_));
    card(
        tr("Bitte bestätigen"),
        None,
        container(column![text(question).size(14).color(p().text), row![ui::btn(yes, if danger { Kind::Danger } else { Kind::Primary }).on_press(msg(Msg::Confirmed)), ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(msg(Msg::Cancel))].spacing(8)].spacing(10)).padding([10, 16]),
    )
}

fn connect_view<'a>(st: &'a State, s: &Value, first: bool) -> Element<'a, Message> {
    let mut col = column![].spacing(10);
    if first {
        col = col.push(note(tr("Sync und Backups in deiner eigenen Cloud, zusätzlich zum direkten Sync zwischen deinen Geräten. Einmal anmelden genügt: gekoppelte Geräte bekommen das Konto mit. Auf Wunsch schützt ein Wiederherstellungscode die Daten Ende-zu-Ende (beim Konto einschalten).")));
    }
    if let Some(l) = s["login"].as_object() {
        let kind = l["kind"].as_str().unwrap_or_default();
        let name = if kind == "google" { "Google Drive" } else { "OneDrive" };
        col = col.push(text(trf("Anmeldung bei {} läuft im Browser …", &[&name])).size(14).color(p().text));
        if let Some(e) = l["error"].as_str().filter(|e| !e.is_empty()) {
            col = col.push(text(e.to_string()).size(12).color(p().accent));
        }
        let url = l["url"].as_str().unwrap_or_default().to_string();
        col = col.push(row![ui::btn(tr("Seite erneut öffnen"), Kind::Secondary).on_press(msg(Msg::Copy(url.clone()))), ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(msg(Msg::Do(args(&["cancel-login"]))))].spacing(8));
    }
    let google = s["providers"]["google"].as_bool().unwrap_or(false);
    let onedrive = s["providers"]["onedrive"].as_bool().unwrap_or(false);
    // Signing in is the way to go: no folder, no path, the account reaches the other devices.
    col = col.push(text(tr("Empfohlen: anmelden – kein Pfad nötig")).size(15).color(p().text));
    col = col.push(note(tr("Ein Klick, dann im Browser anmelden. n0te legt in deinem Konto einen eigenen App-Ordner an und findet ihn auf deinen anderen Geräten wieder.")));
    col = col.push(
        row![
            // Not set up in this build: plainly not a button to press.
            ui::btn(tr("Mit Google Drive anmelden"), if google { Kind::Primary } else { Kind::Quiet }).on_press_maybe(google.then(|| msg(Msg::Connect("google")))),
            ui::btn(tr("Mit OneDrive anmelden"), if onedrive { Kind::Primary } else { Kind::Quiet }).on_press_maybe(onedrive.then(|| msg(Msg::Connect("onedrive")))),
        ]
        .spacing(8)
        .wrap(),
    );
    if !google || !onedrive {
        col = col.push(note(tr("Ausgegraut: in dieser n0te-Version noch nicht eingerichtet (es fehlt die App-Registrierung beim Anbieter).")));
    }
    if crate::ios::supported() {
        col = col.push(ui::btn(tr("iCloud Drive: Ordner wählen"), Kind::Primary).on_press(msg(Msg::PickFolder)));
        col = col.push(note(tr("Wähle (oder lege an) einen Ordner in iCloud Drive, z. B. „n0te“. iPadOS hält ihn mit iCloud abgeglichen.")));
    } else {
        col = col.push(Space::new().height(6));
        col = col.push(caption(tr("Oder ein Ordner auf diesem Computer")));
        col = col.push(note(tr("Ein Ordner, den ein anderes Programm mit der Cloud abgleicht (OneDrive, Google Drive für Desktop, iCloud, Nextcloud, Dropbox), oder ein USB-Stick. n0te legt darin einen Ordner „n0te“ an und lässt den Rest in Ruhe.")));
        // One tap for the folders found on this computer (not those connected already).
        let connected: Vec<PathBuf> = s["accounts"].as_array().map(|l| l.iter().filter_map(|a| a["path"].as_str().filter(|p| !p.is_empty()).map(PathBuf::from)).collect()).unwrap_or_default();
        for (name, path) in st.suggestions.iter().flatten() {
            if connected.iter().any(|c| c == path || c.parent() == Some(path.as_path())) {
                continue;
            }
            col = col.push(
                row![
                    text(name.clone()).size(14).color(p().text).width(Length::Fixed(150.0)),
                    text(crate::app::shown_path(path)).size(12).font(theme::MONO).color(p().muted).width(Length::Fill),
                    ui::btn(tr("Verbinden"), Kind::Secondary).on_press(msg(Msg::ConnectPath(path.clone()))),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        col = col.push(ui::btn(tr("Ordner wählen …"), Kind::Secondary).on_press(msg(Msg::PickFolder)));
        col = col.push(
            row![
                text_input(tr("oder den Pfad eines Ordners einfügen"), &st.folder).on_input(|s| msg(Msg::FolderInput(s))).on_submit(msg(Msg::ConnectFolder)).padding([8, 12]).size(13).style(theme::field),
                ui::btn(tr("Ordner verbinden"), Kind::Quiet).on_press_maybe((!st.folder.trim().is_empty()).then(|| msg(Msg::ConnectFolder))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    if let Some(e) = &st.error {
        col = col.push(text(e.clone()).size(12).color(p().accent));
    }
    if let Some(r) = s["result"].as_str().filter(|r| !r.is_empty()) {
        col = col.push(text(r.to_string()).size(12).font(theme::meta_font()).color(p().muted));
    }
    card(tr("Verbinden"), None, container(col).padding([10, 16]))
}

fn general_view<'a>(s: &Value) -> Element<'a, Message> {
    let g = &s["settings"];
    let flag = |k: &str| g[k].as_bool().unwrap_or(false);
    let set = |k: &str, on: bool| msg(Msg::Do(args(&["set-global", k, if on { "on" } else { "off" }])));
    let every = g["pull_every_s"].as_u64().unwrap_or(120);
    let every_msg = |v: &str| msg(Msg::Do(args(&["set-global", "pull_every_s", v])));
    card(
        tr("Allgemein"),
        None,
        column![
            toggle(tr("Konten an meine Geräte weitergeben"), Some(tr("Gekoppelte Geräte bekommen Anmeldung und Schlüssel über die direkte, verschlüsselte Verbindung")), flag("share_accounts"), set("share_accounts", !flag("share_accounts"))),
            toggle(tr("Pausieren"), Some(tr("Nichts hoch- oder herunterladen, bis du es wieder einschaltest")), flag("paused"), set("paused", !flag("paused"))),
            container(caption(tr("Nach Änderungen anderer Geräte sehen"))).padding([6, 16]),
            choices(vec![
                (tr("Jede Minute"), every == 60, every_msg("60")),
                (tr("Alle 2 Minuten"), every == 120, every_msg("120")),
                (tr("Alle 10 Minuten"), every == 600, every_msg("600")),
                (tr("Stündlich"), every == 3600, every_msg("3600")),
            ]),
        ]
        .spacing(2),
    )
}

/// SETTINGS › Diagnose › Testmodus.
pub fn diag_view(app: &App) -> Element<'_, Message> {
    let st = &app.cloud;
    let on = n0te_platform::diag::enabled();
    let mut col = column![toggle(
        tr("Testmodus"),
        Some(tr("Zeichnet genau auf, was n0te tut, mit einem Bild des Fensters etwa jede Sekunde – fast wie eine Bildschirmaufnahme")),
        on,
        msg(Msg::DiagToggle(!on))
    )]
    .spacing(6);
    // How long it stays on (a reminder every five minutes while it is).
    let minutes = st.diag_minutes.unwrap_or(DIAG_DEFAULT_MINUTES);
    col = col.push(container(caption(tr("Wie lange"))).padding([6, 16]));
    col = col.push(choices(vec![
        (tr("15 Minuten"), minutes == 15, msg(Msg::DiagMinutes(15))),
        (tr("30 Minuten"), minutes == 30, msg(Msg::DiagMinutes(30))),
        (tr("1 Stunde"), minutes == 60, msg(Msg::DiagMinutes(60))),
        (tr("2 Stunden"), minutes == 120, msg(Msg::DiagMinutes(120))),
        (tr("Bis ich ihn ausschalte"), minutes == 0, msg(Msg::DiagMinutes(0))),
    ]));
    let mut inner = column![].spacing(8);
    if let Some((start, end)) = n0te_platform::diag::times() {
        let since = n0te_platform::local_time(start / 1000);
        inner = inner.push(note(if end > 0 { trf("Läuft seit {}, geht um {} von selbst aus", &[&since, &n0te_platform::local_time(end / 1000)]) } else { trf("Läuft seit {}, ohne Zeitlimit", &[&since]) }));
    }
    if let Some(d) = &st.diag {
        inner = inner.push(note(trf("{} Ereignisse · {} Bilder · {}", &[&d["events"].as_u64().unwrap_or(0), &d["frames"].as_u64().unwrap_or(0), &size(d["bytes"].as_u64().unwrap_or(0))])));
    }
    inner = inner.push(
        row![
            ui::btn(tr("Protokoll teilen"), Kind::Primary).on_press(msg(Msg::DiagShare)),
            ui::btn(tr("Aktualisieren"), Kind::Quiet).on_press(msg(Msg::DiagRefresh)),
            ui::btn(tr("Löschen"), Kind::Quiet).on_press(msg(Msg::DiagClear)),
        ]
        .spacing(8),
    );
    inner = inner.push(note(if crate::ios::supported() {
        tr("„Teilen“ packt alles in eine Datei und öffnet das Teilen-Menü (WhatsApp, Mail, AirDrop). Sie enthält Bilder deiner Notizen: schick sie nur, wem du sie zeigen willst.")
    } else {
        tr("„Teilen“ packt alles in eine Zip-Datei in Downloads und öffnet den Ordner: dann z. B. in WhatsApp oder eine Mail ziehen. Sie enthält Bilder deiner Notizen: schick sie nur, wem du sie zeigen willst.")
    }));
    if let Some(f) = &st.diag_file {
        inner = inner.push(row![text(crate::app::shown_path(f)).size(12).font(theme::MONO).color(p().text).width(Length::Fill), ui::btn(tr("Öffnen"), Kind::Quiet).on_press(Message::OpenPath(f.parent().map(std::path::Path::to_path_buf).unwrap_or_default()))].spacing(8).align_y(Alignment::Center));
    }
    col = col.push(container(inner).padding([4, 16]));
    card(tr("Testmodus"), Some(tr("Für Fehler, die nur bei dir auftreten: einschalten, den Fehler auslösen, Protokoll teilen.")), col)
}

// --- test mode: the record ---------------------------------------------------------------

/// A tick a second while test mode is on (a picture of the window each time it changed), and
/// one more when it went off (its time ran out: the app offers the record then).
pub fn diag_ticks() -> iced::futures::stream::BoxStream<'static, ()> {
    use iced::futures::StreamExt;
    let (tx, rx) = iced::futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        loop {
            let on = n0te_platform::diag::enabled();
            if tx.unbounded_send(()).is_err() || !on {
                break;
            }
            std::thread::sleep(Duration::from_millis(1000));
        }
    });
    rx.boxed()
}

/// Every tick while test mode is on: a reminder every five minutes, and when its time ran out,
/// that it is off (with "Protokoll teilen").
pub fn diag_tick(app: &mut App) {
    let st = &mut app.cloud;
    if n0te_platform::diag::take_expired().is_some() {
        st.diag_banner = Some(DiagBanner::Expired);
        st.diag_reminded = 0;
        return;
    }
    let Some((start, _)) = n0te_platform::diag::times() else { return };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let mark = now.saturating_sub(start) / 60_000 / 5 * 5;
    if mark >= 5 && mark > st.diag_reminded {
        st.diag_reminded = mark;
        st.diag_banner = Some(DiagBanner::Reminder(mark));
    }
}

/// Over every screen: a chip while test mode is on (it leads to the settings), and the banner
/// (a reminder every five minutes, or that it ran out).
pub fn diag_layer(app: &App) -> Option<Element<'_, Message>> {
    let times = n0te_platform::diag::times();
    let banner = app.cloud.diag_banner;
    if times.is_none() && banner.is_none() {
        return None;
    }
    let mut col = column![].spacing(8);
    if let Some(b) = banner {
        let said = match b {
            DiagBanner::Reminder(m) => trf("Testmodus läuft seit {} min – er zeichnet alles auf, was n0te tut", &[&m]),
            DiagBanner::Expired => tr("Testmodus ist abgelaufen und jetzt aus.").to_string(),
        };
        let mut r = row![text(said).size(13).color(p().text)].spacing(6).align_y(Alignment::Center);
        if b != DiagBanner::Expired {
            r = r.push(ui::btn(tr("Ausschalten"), Kind::Quiet).padding([4, 8]).on_press(msg(Msg::DiagToggle(false))));
        }
        r = r.push(ui::btn(tr("Protokoll teilen"), Kind::Primary).padding([4, 8]).on_press(msg(Msg::DiagShare)));
        r = r.push(button(ui::glyph(ui::Glyph::Close, p().muted, 14.0)).padding(5).on_press(msg(Msg::DiagBannerClose)).style(theme::ghost));
        col = col.push(container(r).padding(iced::Padding { top: 6.0, right: 8.0, bottom: 6.0, left: 16.0 }).max_width(760).style(ui::bar_style(20.0)));
    }
    if let Some((_, end)) = times {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        let label = if end > 0 { trf("Testmodus · noch {} min", &[&(end.saturating_sub(now) / 60_000 + 1)]) } else { tr("Testmodus läuft").to_string() };
        let chip = button(row![text("●").size(12).color(p().accent), text(label).size(12).font(theme::meta_font()).color(p().text)].spacing(6).align_y(Alignment::Center)).padding([5, 12]).on_press(msg(Msg::DiagOpen)).style(theme::ghost);
        col = col.push(container(chip).style(ui::bar_style(14.0)));
    }
    Some(container(col).align_bottom(Length::Fill).align_left(Length::Fill).padding(iced::Padding { bottom: 22.0, left: 16.0, ..iced::Padding::ZERO }).into())
}

/// Messages that only say that time passed or a picture is ready: not worth a line each.
const QUIET: &[&str] = &["Tick", "TileReady", "FormulaReady", "DiagTick", "DiagShot", "Saved", "TextSettle", "WindowSize", "Polled", "Live(Presence", "Live(Stroke", "Live(Laser"];
/// Messages that may carry a secret (a recovery code, a pairing code, what was copied): only
/// their name goes in.
const SECRET: &[&str] = &["Cloud(Code(", "Cloud(GotCode(", "Cloud(Prepared(", "Cloud(Unlock(", "Cloud(Got(", "Cloud(Copy(", "Cloud(Connected(", "CopyText(", "PairEnter(", "PairAccept", "PairAccepted(", "Join"];

/// One line per message the app handles (what was clicked, typed, opened …).
pub fn diag_message(m: &Message) {
    use std::sync::Mutex;
    static LAST: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);
    let full = format!("{m:?}");
    if QUIET.iter().any(|q| full.starts_with(q)) {
        return;
    }
    let name: String = full.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    // A drag or a stream of moves: one line per 200 ms of the same kind.
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        let now = std::time::Instant::now();
        if let Some((n, t)) = last.as_ref()
            && *n == name
            && now.duration_since(*t) < Duration::from_millis(200)
        {
            return;
        }
        *last = Some((name.clone(), now));
    }
    let line = if let Some(prefix) = SECRET.iter().find(|s| full.starts_with(**s)) {
        format!("{} (Inhalt ausgelassen)", prefix.trim_end_matches('('))
    } else if full.len() > 400 {
        format!("{}…", full.chars().take(400).collect::<String>())
    } else {
        full
    };
    n0te_platform::diag::log("ui", line);
}

/// A picture of the window, shrunk to at most 1280 px wide and stored as a JPEG, on a thread
/// of its own; skipped if nothing changed since the last one.
pub fn diag_frame(shot: iced::window::Screenshot) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static LAST: AtomicU64 = AtomicU64::new(0);
    std::thread::spawn(move || {
        let (w, h) = (shot.size.width as usize, shot.size.height as usize);
        if w == 0 || h == 0 || shot.rgba.len() < w * h * 4 {
            return;
        }
        let step = w.div_ceil(1280).max(1);
        let (ow, oh) = (w / step, h / step);
        let mut rgb = Vec::with_capacity(ow * oh * 3);
        for y in 0..oh {
            for x in 0..ow {
                let i = ((y * step) * w + x * step) * 4;
                rgb.extend_from_slice(&shot.rgba[i..i + 3]);
            }
        }
        let hash = blake3_like(&rgb);
        if LAST.swap(hash, Ordering::Relaxed) == hash {
            return;
        }
        let mut out = Vec::new();
        if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 62).encode(&rgb, ow as u32, oh as u32, image::ExtendedColorType::Rgb8).is_ok() {
            n0te_platform::diag::frame(&out);
        }
    });
}

/// A quick 64-bit fingerprint (FNV-1a over every 7th byte): only "did the picture change".
fn blake3_like(b: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &x in b.iter().step_by(7) {
        h ^= x as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h ^ b.len() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn cloud_folders_are_found_where_their_programs_keep_them() {
        let home = PathBuf::from("/u/anna");
        let dirs: Vec<PathBuf> = ["/u/anna/OneDrive - Firma", "/u/anna/iCloudDrive", "/G/My Drive", "/u/anna/Nextcloud", "/d/Dropbox (Privat)", "/u/anna/Dropbox", "/u/anna/OneDrive"].iter().map(PathBuf::from).collect();
        let env = |k: &str| match k {
            "OneDrive" => Some("/u/anna/OneDrive".to_string()),
            "OneDriveCommercial" => Some("/u/anna/OneDrive - Firma".to_string()),
            "APPDATA" => Some("/u/anna/AppData".to_string()),
            _ => None,
        };
        let read = |p: &Path| (p == Path::new("/u/anna/AppData/Dropbox/info.json")).then(|| r#"{"personal": {"path": "/d/Dropbox (Privat)", "host": 1}}"#.to_string());
        let found = cloud_folders_in(&env, Some(&home), &[PathBuf::from("/F"), PathBuf::from("/G")], &|p| dirs.iter().any(|d| d == p), &read);
        // Compared as paths, not as text: Windows joins with `\`.
        let names: Vec<(&str, &Path)> = found.iter().map(|(n, p)| (n.as_str(), p.as_path())).collect();
        assert_eq!(
            names,
            [
                ("OneDrive", "/u/anna/OneDrive"),
                ("OneDrive (Arbeit oder Schule)", "/u/anna/OneDrive - Firma"),
                ("Google Drive", "/G/My Drive"),
                ("iCloud Drive", "/u/anna/iCloudDrive"),
                ("Nextcloud", "/u/anna/Nextcloud"),
                ("Dropbox", "/d/Dropbox (Privat)"),
                ("Dropbox", "/u/anna/Dropbox"),
            ]
            .map(|(n, p)| (n, Path::new(p))),
            "each once, only folders that are there"
        );
        assert!(cloud_folders_in(&|_| None, None, &[], &|_| true, &|_| None).is_empty());
    }
}
