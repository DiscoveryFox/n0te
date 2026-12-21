//! Updates for the Windows programs, from n0te's GitHub releases: install once, then every new
//! version arrives by itself. A while after start (and every few hours) the app looks for a
//! newer release, downloads the installer for this PC (x64 / ARM64) in the background and checks
//! its SHA-256 against the release's. Then it installs at the next start, or at once with
//! "Neu starten": the installer runs silently (`/S /UPDATE`), keeps the programs that were
//! installed, and starts the app again (`/RELAUNCH=`). A portable copy (not where the installer
//! put n0te) is never changed; it only says that a new version is out.
//!
//! Linux: an AppImage replaces itself with the new one, a copy installed from the archive into
//! ~/.local runs the new archive's install.sh (n0te-sync restarts with it), both checked by
//! SHA-256 and applied at the next start (or "Neu starten"); a .deb / .rpm in /usr only says
//! that a new version is out (the system's package manager installs it); a build from source
//! is left alone.
//!
//! The iPad app can't replace itself (an app put on the iPad with AltStore, SideStore or a
//! developer account is updated by those): it only looks for a newer release with an iPad app
//! (`n0te-<version>-ipad.ipa`) and offers its page ([`Status::Available`]).
//!
//! The repo is [`DEFAULT_REPO`] unless the settings name another; updates can be switched off.
//! GitHub only shows releases of a public repo without logging in.

use serde_json::Value;

/// Where n0te's releases are.
pub const DEFAULT_REPO: &str = "DiscoveryFox/n0te";
/// This program's version (the suite version).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What the updater is doing / found.
#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// Nothing yet (or switched off / not Windows).
    Idle,
    Checking,
    UpToDate,
    /// The installer of this version is downloaded and checked: ready to install.
    Ready(String),
    /// A portable copy: a newer version is out (release page).
    Available(String, String),
    Failed(String),
}

/// A release that fits: its version, the installer's name and URL, its SHA-256 (if GitHub gave
/// one), and the release page.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    pub asset: String,
    pub url: String,
    pub sha256: Option<String>,
    pub page: String,
}

/// Whether the updater runs on this system at all.
pub fn supported() -> bool {
    cfg!(any(windows, target_os = "ios", target_os = "linux"))
}

/// This PC's installer architecture.
pub fn arch() -> &'static str {
    if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" }
}

/// "Vorabversionen anbieten" (Einstellungen › Über n0te): pre-releases are offered too.
static PRE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_prerelease(on: bool) {
    PRE.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn prerelease() -> bool {
    PRE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether version `a` is newer than `b` ("0.33.0" > "0.32.1"; "v0.32.1" works too; a release
/// is newer than its pre-releases: 1.0.0 > 1.0.0-beta.1 > 1.0.0-alpha.2 > 0.53.0, core `release`).
pub fn newer(a: &str, b: &str) -> bool {
    n0te_core::release::newer(a, b)
}

/// A release of the list that may be offered: not a draft, and a pre-release only with `pre`.
/// Its version (with its label: "1.0.0-alpha.1").
fn offered(r: &Value, pre: bool) -> Option<String> {
    if r["draft"].as_bool().unwrap_or(false) {
        return None;
    }
    let version = n0te_core::release::version_of(r["tag_name"].as_str().unwrap_or_default())?;
    let is_pre = r["prerelease"].as_bool().unwrap_or(false) || n0te_core::release::is_pre(&version);
    (pre || !is_pre).then_some(version)
}

/// The newest release newer than `current` with an installer for `arch`, from the GitHub API's
/// list of releases. Drafts never, pre-releases only with "Vorabversionen anbieten".
pub fn pick(releases: &Value, current: &str, arch: &str) -> Option<Release> {
    pick_pre(releases, current, arch, prerelease())
}

/// [`pick`] with pre-releases or without.
pub fn pick_pre(releases: &Value, current: &str, arch: &str, pre: bool) -> Option<Release> {
    pick_named(releases, current, pre, |version| format!("n0te-{version}-windows-{arch}-setup.exe"))
}

/// The newest release newer than `current` with an iPad app (`n0te-<version>-ipad.ipa`).
pub fn pick_ipad(releases: &Value, current: &str) -> Option<Release> {
    pick_named(releases, current, prerelease(), |version| format!("n0te-{version}-ipad.ipa"))
}

fn pick_named(releases: &Value, current: &str, pre: bool, asset: impl Fn(&str) -> String) -> Option<Release> {
    let mut best: Option<Release> = None;
    for r in releases.as_array()? {
        let Some(version) = offered(r, pre) else { continue };
        if !newer(&version, current) || best.as_ref().is_some_and(|b| !newer(&version, &b.version)) {
            continue;
        }
        let want = asset(&version);
        let Some(a) = r["assets"].as_array().and_then(|a| a.iter().find(|a| a["name"].as_str() == Some(want.as_str()))) else { continue };
        let Some(url) = a["browser_download_url"].as_str() else { continue };
        let sha256 = a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).map(str::to_lowercase);
        best = Some(Release { version, asset: want, url: url.to_string(), sha256, page: r["html_url"].as_str().unwrap_or_default().to_string() });
    }
    best
}

/// What changed in every release after `current` up to `upto`, newest first: (version, its
/// notes, GitHub Markdown). An update that skips versions shows all of them. Drafts and
/// pre-releases only with "Vorabversionen anbieten"; releases without notes are left out.
pub fn notes_between(releases: &Value, current: &str, upto: &str) -> Vec<(String, String)> {
    notes_between_pre(releases, current, upto, prerelease())
}

/// [`notes_between`] with pre-releases or without.
pub fn notes_between_pre(releases: &Value, current: &str, upto: &str, pre: bool) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for r in releases.as_array().into_iter().flatten() {
        let Some(version) = offered(r, pre) else { continue };
        let body = r["body"].as_str().unwrap_or_default().trim();
        if body.is_empty() || !newer(&version, current) || newer(&version, upto) || out.iter().any(|(v, _)| *v == version) {
            continue;
        }
        out.push((version, body.to_string()));
    }
    out.sort_by(|a, b| if newer(&a.0, &b.0) { std::cmp::Ordering::Less } else if newer(&b.0, &a.0) { std::cmp::Ordering::Greater } else { std::cmp::Ordering::Equal });
    out
}

/// Release notes (GitHub Markdown) as (heading, items) for the update dialog, as on Android:
/// "### Added" starts a section (its heading in German), every "- " line is an item and its
/// wrapped lines join it; `**` and backticks go.
pub fn sections(md: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let mut blank = true;
    for raw in md.lines() {
        let l = raw.trim();
        if l.is_empty() {
            blank = true;
            continue;
        }
        if let Some(h) = l.strip_prefix('#') {
            let h = h.trim_start_matches('#').trim();
            let name = match h.to_lowercase().as_str() {
                "added" => "Neu",
                "changed" => "Geändert",
                "fixed" => "Behoben",
                "removed" => "Entfernt",
                _ => h,
            };
            out.push((name.to_string(), Vec::new()));
        } else {
            if out.is_empty() {
                out.push((String::new(), Vec::new()));
            }
            let items = &mut out.last_mut().expect("a section").1;
            if let Some(item) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
                items.push(item.trim().to_string());
            } else if blank || items.is_empty() {
                items.push(l.to_string());
            } else if let Some(last) = items.last_mut() {
                last.push(' ');
                last.push_str(l);
            }
        }
        blank = false;
    }
    out.into_iter().filter(|(_, items)| !items.is_empty()).map(|(h, items)| (h, items.into_iter().map(|i| i.replace("**", "").replace('`', "")).collect())).collect()
}

/// The notes of the update the last look found (see [`notes_between`]); empty before that.
static NOTES: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

/// Keeps what changed up to `version` (the update just found) for the dialogs.
#[cfg_attr(not(any(windows, target_os = "ios", target_os = "linux")), allow(dead_code))]
fn remember(releases: &Value, version: &str) {
    if let Ok(mut n) = NOTES.lock() {
        *n = notes_between(releases, VERSION, version);
    }
}

/// What changed in the update found (newest version first); empty when none is known.
pub fn notes() -> Vec<(String, String)> {
    NOTES.lock().map(|n| n.clone()).unwrap_or_default()
}

/// The SHA-256 of `file` in a SHA256SUMS.txt text ("<hex>  <name>" lines).
pub fn sum_for(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (hash, name) = l.trim().split_once(char::is_whitespace)?;
        (name.trim().trim_start_matches('*') == file).then(|| hash.to_lowercase())
    })
}

/// Before the window opens: a downloaded, newer update installs now (the installer starts this
/// program again afterwards). True: the installer runs, the caller ends the program.
pub fn apply_pending(relaunch: &str) -> bool {
    #[cfg(windows)]
    {
        win::apply_pending(relaunch)
    }
    #[cfg(target_os = "linux")]
    {
        lin::apply_pending(relaunch)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = relaunch;
        false
    }
}

/// "Neu starten": installs the ready update now and starts `relaunch` (laptop | tablet) again.
/// True: the installer runs, the caller ends the program.
pub fn install_now(relaunch: &str) -> bool {
    apply_pending(relaunch)
}

/// Looks for an update and downloads it (blocking: run it on a worker thread).
pub fn check(repo: &str) -> Status {
    #[cfg(windows)]
    {
        win::check(repo)
    }
    #[cfg(target_os = "ios")]
    {
        ipad::check(repo)
    }
    #[cfg(target_os = "linux")]
    {
        lin::check(repo)
    }
    #[cfg(not(any(windows, target_os = "ios", target_os = "linux")))]
    {
        let _ = repo;
        Status::Idle
    }
}

#[cfg(target_os = "ios")]
mod ipad {
    use super::{Status, VERSION, pick_ipad};

    pub fn check(repo: &str) -> Status {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let run = || -> Result<Status, String> {
            let c = reqwest::blocking::Client::builder()
                .user_agent(concat!("n0te-updater/", env!("CARGO_PKG_VERSION")))
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .map_err(|e| e.to_string())?;
            let url = format!("https://api.github.com/repos/{repo}/releases?per_page=20");
            let resp = c.get(&url).header("Accept", "application/vnd.github+json").send().map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("GitHub: {}", resp.status()));
            }
            let json: serde_json::Value = serde_json::from_str(&resp.text().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            Ok(match pick_ipad(&json, VERSION) {
                Some(rel) => {
                    super::remember(&json, &rel.version);
                    Status::Available(rel.version, rel.page)
                }
                None => Status::UpToDate,
            })
        };
        run().unwrap_or_else(Status::Failed)
    }
}

#[cfg(windows)]
mod win {
    use super::{Release, Status, VERSION, arch, newer, pick, sum_for};
    use sha2::{Digest, Sha256};
    use std::io::Read;
    use std::path::{Path, PathBuf};

    fn dir() -> PathBuf {
        n0te_platform::paths::cache_dir().with_file_name("updates")
    }

    fn pending_file() -> PathBuf {
        dir().join("pending.txt")
    }

    /// Where the installer put n0te (HKCU\Software\n0te InstallDir), if it did.
    fn install_dir() -> Option<PathBuf> {
        use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
        let key: Vec<u16> = "Software\\n0te".encode_utf16().chain([0]).collect();
        let val: Vec<u16> = "InstallDir".encode_utf16().chain([0]).collect();
        let mut buf = vec![0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        // SAFETY: buffers and lengths are ours.
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), val.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len) };
        if r != 0 {
            return None;
        }
        let n = (len as usize / 2).saturating_sub(1);
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
    }

    /// This program runs from the installed copy (not a portable one).
    fn installed() -> bool {
        let (Some(dir), Ok(exe)) = (install_dir(), std::env::current_exe()) else { return false };
        let Some(here) = exe.parent() else { return false };
        let norm = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
        norm(here) == norm(&dir)
    }

    fn client() -> Result<reqwest::blocking::Client, String> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        reqwest::blocking::Client::builder()
            .user_agent(concat!("n0te-updater/", env!("CARGO_PKG_VERSION")))
            .timeout(std::time::Duration::from_secs(600))
            .build()
            .map_err(|e| e.to_string())
    }

    fn sha256_of(path: &Path) -> Result<String, String> {
        let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = f.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
    }

    pub fn check(repo: &str) -> Status {
        match run(repo) {
            Ok(s) => s,
            Err(e) => Status::Failed(e),
        }
    }

    fn run(repo: &str) -> Result<Status, String> {
        let c = client()?;
        let url = format!("https://api.github.com/repos/{repo}/releases?per_page=20");
        let resp = c.get(&url).header("Accept", "application/vnd.github+json").send().map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("GitHub: {}", resp.status()));
        }
        let json: serde_json::Value = serde_json::from_str(&resp.text().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let Some(rel) = pick(&json, VERSION, arch()) else { return Ok(Status::UpToDate) };
        super::remember(&json, &rel.version);
        if !installed() {
            return Ok(Status::Available(rel.version, rel.page));
        }
        // Already downloaded?
        if let Some((v, path)) = read_pending()
            && v == rel.version
            && path.is_file()
        {
            return Ok(Status::Ready(v));
        }
        let sha = match &rel.sha256 {
            Some(s) => s.clone(),
            None => sums(&c, &json, &rel)?.ok_or("keine Prüfsumme in der Release")?,
        };
        std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
        let dest = dir().join(&rel.asset);
        let part = dest.with_extension("part");
        let mut resp = c.get(&rel.url).send().map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("Download: {}", resp.status()));
        }
        let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        resp.copy_to(&mut out).map_err(|e| e.to_string())?;
        drop(out);
        let got = sha256_of(&part)?;
        if got != sha {
            let _ = std::fs::remove_file(&part);
            return Err("Prüfsumme stimmt nicht; Update verworfen".into());
        }
        std::fs::rename(&part, &dest).map_err(|e| e.to_string())?;
        std::fs::write(pending_file(), format!("{}\n{}\n", rel.version, dest.display())).map_err(|e| e.to_string())?;
        Ok(Status::Ready(rel.version))
    }

    /// The installer's SHA-256 from the release's SHA256SUMS.txt.
    fn sums(c: &reqwest::blocking::Client, json: &serde_json::Value, rel: &Release) -> Result<Option<String>, String> {
        let Some(r) = json.as_array().and_then(|a| a.iter().find(|r| r["assets"].as_array().is_some_and(|a| a.iter().any(|a| a["name"].as_str() == Some(rel.asset.as_str()))))) else { return Ok(None) };
        let Some(url) = r["assets"].as_array().and_then(|a| a.iter().find(|a| a["name"].as_str() == Some("SHA256SUMS.txt"))).and_then(|a| a["browser_download_url"].as_str()) else { return Ok(None) };
        let text = c.get(url).send().and_then(|r| r.text()).map_err(|e| e.to_string())?;
        Ok(sum_for(&text, &rel.asset))
    }

    fn read_pending() -> Option<(String, PathBuf)> {
        let text = std::fs::read_to_string(pending_file()).ok()?;
        let mut l = text.lines();
        Some((l.next()?.trim().to_string(), PathBuf::from(l.next()?.trim())))
    }

    pub fn apply_pending(relaunch: &str) -> bool {
        let Some((v, path)) = read_pending() else { return false };
        // Gone either way: a failed install must not start over at every launch.
        let _ = std::fs::remove_file(pending_file());
        if !newer(&v, VERSION) || !path.is_file() || !installed() {
            let _ = std::fs::remove_file(&path);
            return false;
        }
        let relaunch = format!("/RELAUNCH={relaunch}");
        n0te_platform::spawn_detached(&path, &["/S", "/UPDATE", &relaunch]).is_ok()
    }
}

/// How this copy of n0te was installed on Linux, which decides how it is updated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinuxInstall {
    /// An AppImage (its file, `$APPIMAGE`): replaced by the new AppImage.
    AppImage(std::path::PathBuf),
    /// Installed from the archive into ~/.local (that bin folder): the new archive's install.sh.
    Archive(std::path::PathBuf),
    /// A .deb / .rpm in /usr: only "a new version is out".
    Package,
    /// Anything else (a build from source): no updates.
    Other,
}

/// Which [`LinuxInstall`] the program at `exe` is (`appimage`: `$APPIMAGE`, `home`: `$HOME`).
pub fn linux_install(appimage: Option<&str>, exe: &std::path::Path, home: Option<&std::path::Path>) -> LinuxInstall {
    if let Some(a) = appimage.filter(|a| !a.is_empty()) {
        return LinuxInstall::AppImage(std::path::PathBuf::from(a));
    }
    if let Some(bin) = home.map(|h| h.join(".local").join("bin"))
        && exe.parent() == Some(bin.as_path())
    {
        return LinuxInstall::Archive(bin);
    }
    if exe.starts_with("/usr") {
        return LinuxInstall::Package;
    }
    LinuxInstall::Other
}

/// The release file a Linux install of `kind` updates from, for `version`.
pub fn linux_asset(kind: &LinuxInstall, version: &str) -> String {
    match kind {
        LinuxInstall::AppImage(_) => format!("n0te-{version}-linux-x86_64.AppImage"),
        _ => format!("n0te-{version}-linux-x64.tar.gz"),
    }
}

#[cfg(target_os = "linux")]
mod lin {
    use super::{LinuxInstall, Release, Status, VERSION, linux_asset, linux_install, newer, pick_named, prerelease, sum_for};
    use sha2::{Digest, Sha256};
    use std::io::Read;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    fn dir() -> PathBuf {
        n0te_platform::paths::cache_dir().with_file_name("updates")
    }

    fn pending_file() -> PathBuf {
        dir().join("pending.txt")
    }

    fn current() -> LinuxInstall {
        let appimage = std::env::var("APPIMAGE").ok();
        let exe = std::env::current_exe().unwrap_or_default();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        linux_install(appimage.as_deref(), &exe, home.as_deref())
    }

    fn client() -> Result<reqwest::blocking::Client, String> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        reqwest::blocking::Client::builder()
            .user_agent(concat!("n0te-updater/", env!("CARGO_PKG_VERSION")))
            .timeout(std::time::Duration::from_secs(600))
            .build()
            .map_err(|e| e.to_string())
    }

    fn sha256_of(path: &Path) -> Result<String, String> {
        let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = f.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
    }

    pub fn check(repo: &str) -> Status {
        match run(repo) {
            Ok(s) => s,
            Err(e) => Status::Failed(e),
        }
    }

    fn run(repo: &str) -> Result<Status, String> {
        let kind = current();
        // A build from source, or a machine the releases have no build for: nothing to do.
        if kind == LinuxInstall::Other || !cfg!(target_arch = "x86_64") {
            return Ok(Status::Idle);
        }
        let c = client()?;
        let url = format!("https://api.github.com/repos/{repo}/releases?per_page=20");
        let resp = c.get(&url).header("Accept", "application/vnd.github+json").send().map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("GitHub: {}", resp.status()));
        }
        let json: serde_json::Value = serde_json::from_str(&resp.text().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let Some(rel) = pick_named(&json, VERSION, prerelease(), |v| linux_asset(&kind, v)) else { return Ok(Status::UpToDate) };
        super::remember(&json, &rel.version);
        if kind == LinuxInstall::Package {
            return Ok(Status::Available(rel.version, rel.page));
        }
        if let Some((v, path)) = read_pending()
            && v == rel.version
            && path.exists()
        {
            return Ok(Status::Ready(v));
        }
        let sha = match &rel.sha256 {
            Some(s) => s.clone(),
            None => sums(&c, &json, &rel)?.ok_or("keine Prüfsumme in der Release")?,
        };
        std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
        let dest = dir().join(&rel.asset);
        let part = dir().join(format!("{}.part", rel.asset));
        let mut resp = c.get(&rel.url).send().map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("Download: {}", resp.status()));
        }
        let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        resp.copy_to(&mut out).map_err(|e| e.to_string())?;
        drop(out);
        let got = sha256_of(&part)?;
        if got != sha {
            let _ = std::fs::remove_file(&part);
            return Err("Prüfsumme stimmt nicht; Update verworfen".into());
        }
        std::fs::rename(&part, &dest).map_err(|e| e.to_string())?;
        let ready = match &kind {
            LinuxInstall::AppImage(_) => {
                std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
                dest
            }
            _ => {
                // The archive unpacked next to it; its install.sh runs at the next start.
                let out = dir().join(format!("n0te-{}", rel.version));
                let _ = std::fs::remove_dir_all(&out);
                std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
                let ok = std::process::Command::new("tar").arg("xzf").arg(&dest).arg("-C").arg(&out).arg("--strip-components=1").status().is_ok_and(|s| s.success());
                let _ = std::fs::remove_file(&dest);
                if !ok || !out.join("install.sh").is_file() {
                    let _ = std::fs::remove_dir_all(&out);
                    return Err("Update ließ sich nicht entpacken".into());
                }
                out
            }
        };
        std::fs::write(pending_file(), format!("{}\n{}\n", rel.version, ready.display())).map_err(|e| e.to_string())?;
        Ok(Status::Ready(rel.version))
    }

    /// The file's SHA-256 from the release's SHA256SUMS.txt.
    fn sums(c: &reqwest::blocking::Client, json: &serde_json::Value, rel: &Release) -> Result<Option<String>, String> {
        let Some(r) = json.as_array().and_then(|a| a.iter().find(|r| r["assets"].as_array().is_some_and(|a| a.iter().any(|a| a["name"].as_str() == Some(rel.asset.as_str()))))) else { return Ok(None) };
        let Some(url) = r["assets"].as_array().and_then(|a| a.iter().find(|a| a["name"].as_str() == Some("SHA256SUMS.txt"))).and_then(|a| a["browser_download_url"].as_str()) else { return Ok(None) };
        let text = c.get(url).send().and_then(|r| r.text()).map_err(|e| e.to_string())?;
        Ok(sum_for(&text, &rel.asset))
    }

    fn read_pending() -> Option<(String, PathBuf)> {
        let text = std::fs::read_to_string(pending_file()).ok()?;
        let mut l = text.lines();
        Some((l.next()?.trim().to_string(), PathBuf::from(l.next()?.trim())))
    }

    /// At start (or "Neu starten"): the downloaded update goes in and n0te starts again. True:
    /// the new n0te runs, the caller ends this one.
    pub fn apply_pending(relaunch: &str) -> bool {
        let _ = relaunch; // one program on Linux
        let Some((v, path)) = read_pending() else { return false };
        // Gone either way: a failed update must not start over at every launch.
        let _ = std::fs::remove_file(pending_file());
        if !newer(&v, VERSION) {
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::remove_dir_all(&path);
            return false;
        }
        match current() {
            LinuxInstall::AppImage(file) if path.is_file() => {
                // Copied next to the AppImage (the same file system), then moved over it in one step.
                let staged = file.with_extension("new");
                let moved = std::fs::copy(&path, &staged).is_ok()
                    && std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755)).is_ok()
                    && std::fs::rename(&staged, &file).is_ok();
                let _ = std::fs::remove_file(&staged);
                let _ = std::fs::remove_file(&path);
                moved && n0te_platform::spawn_detached(&file, &[]).is_ok()
            }
            LinuxInstall::Archive(bin) if path.join("install.sh").is_file() => {
                let ok = std::process::Command::new("sh").arg(path.join("install.sh")).status().is_ok_and(|s| s.success());
                let _ = std::fs::remove_dir_all(&path);
                ok && n0te_platform::spawn_detached(&bin.join("n0te"), &[]).is_ok()
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_knows_how_it_was_installed_and_what_it_updates_from() {
        use std::path::{Path, PathBuf};
        let home = Path::new("/home/anna");
        assert_eq!(linux_install(Some("/home/anna/Apps/n0te.AppImage"), Path::new("/tmp/.mount_x/usr/bin/n0te"), Some(home)), LinuxInstall::AppImage(PathBuf::from("/home/anna/Apps/n0te.AppImage")));
        assert_eq!(linux_install(Some(""), Path::new("/home/anna/.local/bin/n0te"), Some(home)), LinuxInstall::Archive(PathBuf::from("/home/anna/.local/bin")));
        assert_eq!(linux_install(None, Path::new("/usr/bin/n0te"), Some(home)), LinuxInstall::Package);
        assert_eq!(linux_install(None, Path::new("/home/anna/src/n0te/target/release/n0te"), Some(home)), LinuxInstall::Other);
        assert_eq!(linux_asset(&LinuxInstall::AppImage(PathBuf::new()), "0.49.0"), "n0te-0.49.0-linux-x86_64.AppImage");
        assert_eq!(linux_asset(&LinuxInstall::Archive(PathBuf::new()), "0.49.0"), "n0te-0.49.0-linux-x64.tar.gz");
        let json = serde_json::json!([
            { "tag_name": "v0.49.0", "draft": false, "prerelease": false, "html_url": "p49", "assets": [
                { "name": "n0te-0.49.0-linux-x64.tar.gz", "browser_download_url": "tar" },
                { "name": "n0te-0.49.0-linux-x86_64.AppImage", "browser_download_url": "app", "digest": "sha256:AA" }
            ] }
        ]);
        let r = pick_named(&json, "0.48.0", false, |v| linux_asset(&LinuxInstall::AppImage(PathBuf::new()), v)).expect("0.49.0");
        assert_eq!((r.url.as_str(), r.sha256.as_deref()), ("app", Some("aa")));
        assert_eq!(pick_named(&json, "0.48.0", false, |v| linux_asset(&LinuxInstall::Package, v)).unwrap().url, "tar");
    }

    #[test]
    fn versions_compare() {
        assert!(newer("0.33.0", "0.32.9"));
        assert!(newer("v0.32.1", "0.32.0"));
        assert!(newer("1.0", "0.99.99"));
        assert!(!newer("0.32.0", "0.32.0"));
        assert!(!newer("0.32.0", "0.32.1"));
        assert!(!newer("x", "0.1"));
        // 1.0's alphas and betas, as on Android (UpdaterTest).
        for (a, b) in [("1.0.0-alpha.1", "0.53.0"), ("1.0.0-alpha.2", "1.0.0-alpha.1"), ("1.0.0-beta.1", "1.0.0-alpha.2"), ("1.0.0", "1.0.0-beta.1"), ("v1.0.0-alpha.1", "0.53.0")] {
            assert!(newer(a, b) && !newer(b, a), "{a} > {b}");
        }
    }

    #[test]
    fn pre_releases_only_when_offered_and_with_their_label() {
        let json = serde_json::json!([
            { "tag_name": "v1.0.0-alpha.2", "draft": false, "prerelease": true, "html_url": "a2", "body": "- Two", "assets": [{ "name": "n0te-1.0.0-alpha.2-windows-x64-setup.exe", "browser_download_url": "u2" }] },
            { "tag_name": "v1.0.0-alpha.1", "draft": false, "prerelease": true, "html_url": "a1", "body": "- One", "assets": [{ "name": "n0te-1.0.0-alpha.1-windows-x64-setup.exe", "browser_download_url": "u1" }] },
            { "tag_name": "v0.53.0", "draft": false, "prerelease": false, "html_url": "s", "body": "- Old", "assets": [{ "name": "n0te-0.53.0-windows-x64-setup.exe", "browser_download_url": "u0" }] }
        ]);
        assert!(pick_pre(&json, "0.53.0", "x64", false).is_none(), "an alpha only with the switch on");
        let r = pick_pre(&json, "0.53.0", "x64", true).expect("the newest alpha");
        assert_eq!((r.version.as_str(), r.asset.as_str(), r.url.as_str()), ("1.0.0-alpha.2", "n0te-1.0.0-alpha.2-windows-x64-setup.exe", "u2"));
        assert_eq!(pick_pre(&json, "1.0.0-alpha.1", "x64", true).unwrap().version, "1.0.0-alpha.2", "alpha.1 gets alpha.2");
        assert!(pick_pre(&json, "1.0.0-alpha.2", "x64", true).is_none());
        // On an alpha with the switch off: only a release, and 1.0.0 is one.
        let with_final = serde_json::json!([{ "tag_name": "v1.0.0", "draft": false, "prerelease": false, "html_url": "f", "assets": [{ "name": "n0te-1.0.0-windows-x64-setup.exe", "browser_download_url": "uf" }] }]);
        assert_eq!(pick_pre(&with_final, "1.0.0-alpha.2", "x64", false).unwrap().version, "1.0.0");
        let n = notes_between_pre(&json, "0.53.0", "1.0.0-alpha.2", true);
        assert_eq!(n.iter().map(|(v, _)| v.as_str()).collect::<Vec<_>>(), ["1.0.0-alpha.2", "1.0.0-alpha.1"]);
        assert!(notes_between_pre(&json, "0.53.0", "1.0.0-alpha.2", false).is_empty());
    }

    #[test]
    fn the_ipad_app_looks_for_its_ipa() {
        let releases = serde_json::json!([
            { "tag_name": "v0.46.0", "draft": false, "prerelease": false, "html_url": "https://x/0.46", "assets": [{ "name": "n0te-0.46.0-windows-x64-setup.exe", "browser_download_url": "https://x/a.exe" }] },
            { "tag_name": "v0.45.0", "draft": false, "prerelease": false, "html_url": "https://x/0.45", "assets": [{ "name": "n0te-0.45.0-ipad.ipa", "browser_download_url": "https://x/n.ipa", "digest": "sha256:AB" }] },
            { "tag_name": "v0.47.0", "draft": false, "prerelease": true, "html_url": "https://x/0.47", "assets": [{ "name": "n0te-0.47.0-ipad.ipa", "browser_download_url": "https://x/p.ipa" }] }
        ]);
        let r = pick_ipad(&releases, "0.44.1").expect("0.45.0 has an iPad app");
        assert_eq!((r.version.as_str(), r.page.as_str(), r.sha256.as_deref()), ("0.45.0", "https://x/0.45", Some("ab")));
        assert!(pick_ipad(&releases, "0.45.0").is_none(), "0.46.0 has none, 0.47.0 is a pre-release");
    }

    #[test]
    fn picks_the_newest_stable_installer_for_this_arch() {
        let json = serde_json::json!([
            { "tag_name": "v0.34.0", "draft": false, "prerelease": true, "html_url": "p34", "assets": [{ "name": "n0te-0.34.0-windows-x64-setup.exe", "browser_download_url": "u34" }] },
            { "tag_name": "v0.33.1", "draft": false, "prerelease": false, "html_url": "p331", "assets": [{ "name": "n0te-0.33.1-android.apk", "browser_download_url": "a" }] },
            { "tag_name": "v0.33.0", "draft": false, "prerelease": false, "html_url": "p33", "assets": [
                { "name": "n0te-0.33.0-windows-arm64-setup.exe", "browser_download_url": "arm", "digest": "sha256:ABCD" },
                { "name": "n0te-0.33.0-windows-x64-setup.exe", "browser_download_url": "x64", "digest": "sha256:EF01" }
            ] },
            { "tag_name": "v0.32.0", "draft": false, "prerelease": false, "html_url": "p32", "assets": [{ "name": "n0te-0.32.0-windows-x64-setup.exe", "browser_download_url": "old" }] }
        ]);
        let r = pick_pre(&json, "0.32.0", "x64", false).expect("0.33.0");
        assert_eq!((r.version.as_str(), r.url.as_str(), r.sha256.as_deref(), r.page.as_str()), ("0.33.0", "x64", Some("ef01"), "p33"));
        assert_eq!(pick_pre(&json, "0.32.0", "arm64", false).unwrap().url, "arm");
        assert!(pick_pre(&json, "0.33.0", "x64", false).is_none(), "nothing newer (no pre-releases unless asked)");
        assert_eq!(pick_pre(&json, "0.33.0", "x64", true).unwrap().url, "u34", "with \"Vorabversionen anbieten\"");
    }

    #[test]
    fn checksum_lines() {
        let sums = "aa11  n0te-0.33.0-windows-x64-setup.exe\nBB22 *n0te-0.33.0-windows-arm64-setup.exe\n";
        assert_eq!(sum_for(sums, "n0te-0.33.0-windows-arm64-setup.exe").as_deref(), Some("bb22"));
        assert_eq!(sum_for(sums, "nope"), None);
    }

    #[test]
    fn an_update_shows_what_changed_in_every_version_it_brings() {
        let releases = serde_json::json!([
            {"tag_name": "v0.50.0", "body": "### Added\n\n- Later", "draft": false, "prerelease": false},
            {"tag_name": "v0.49.0", "body": "### Fixed\n\n- Pictures turn in\n  one piece", "draft": false, "prerelease": false},
            {"tag_name": "v0.49.1-rc1", "body": "### Added\n\n- Test", "draft": false, "prerelease": true},
            {"tag_name": "v0.48.1", "body": "### Added\n\n- **Tabs** in `Browser`", "draft": false, "prerelease": false},
            {"tag_name": "v0.48.0", "body": "### Added\n\n- Installed already", "draft": false, "prerelease": false},
            {"tag_name": "v0.48.5", "body": "", "draft": false, "prerelease": false},
            {"tag_name": "v0.48.9", "body": "draft", "draft": true, "prerelease": false},
        ]);
        let n = notes_between_pre(&releases, "0.48.0", "0.49.0", false);
        assert_eq!(n.iter().map(|(v, _)| v.as_str()).collect::<Vec<_>>(), ["0.49.0", "0.48.1"]);
        assert_eq!(sections(&n[0].1), vec![("Behoben".to_string(), vec!["Pictures turn in one piece".to_string()])]);
        assert_eq!(sections(&n[1].1), vec![("Neu".to_string(), vec!["Tabs in Browser".to_string()])]);
        assert!(notes_between_pre(&releases, "0.50.0", "0.50.0", false).is_empty());
    }

    #[test]
    fn release_notes_read_like_the_android_dialog() {
        let md = "Wishes after 0.48: tabs.\n\n### Added\n\n- One\n- Two that\n  wraps\n\n### Removed\n\n### Something\n\n* Three";
        assert_eq!(
            sections(md),
            vec![
                (String::new(), vec!["Wishes after 0.48: tabs.".to_string()]),
                ("Neu".to_string(), vec!["One".to_string(), "Two that wraps".to_string()]),
                ("Something".to_string(), vec!["Three".to_string()]),
            ]
        );
    }

}
