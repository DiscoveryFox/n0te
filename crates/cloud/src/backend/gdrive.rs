//! Google Drive (REST v3) with the `drive.file` scope: n0te sees only the files it made itself,
//! in a visible folder "n0te" in My Drive (its subfolders `objects`, `devices`, `backups`).
//! Drive addresses files by id, not by path, so the ids found are remembered; Drive allows two
//! files with one name (two devices creating a folder at the same moment), so lookups take the
//! oldest folder and the newest file of a name, consistently on every device.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::http::{self, TokenSource, enc, ok_bytes, ok_json, status_error};
use super::{Backend, Entry, Quota, split};
use crate::{Error, Result};

const FOLDER: &str = "application/vnd.google-apps.folder";
/// Above this a file goes up as a resumable upload (Drive's limit for a simple one is 5 MB).
const SIMPLE_MAX: usize = 4 << 20;

pub struct GDrive {
    base: String,
    auth: Arc<dyn TokenSource>,
    folder: String,
    /// "" = the app folder, "objects" = a subfolder, "objects/x" = a file.
    ids: Mutex<HashMap<String, String>>,
}

#[derive(Debug, Clone)]
struct Found {
    id: String,
    entry: Entry,
    created: u64,
}

impl GDrive {
    pub fn new(auth: Arc<dyn TokenSource>) -> Self {
        Self::with_base("https://www.googleapis.com", auth, "n0te")
    }

    /// Another server (tests) and app folder name.
    pub fn with_base(base: &str, auth: Arc<dyn TokenSource>, folder: &str) -> Self {
        GDrive { base: base.trim_end_matches('/').to_string(), auth, folder: folder.to_string(), ids: Mutex::new(HashMap::new()) }
    }

    fn cached(&self, key: &str) -> Option<String> {
        self.ids.lock().unwrap().get(key).cloned()
    }

    fn remember(&self, key: &str, id: &str) {
        self.ids.lock().unwrap().insert(key.to_string(), id.to_string());
    }

    fn forget(&self, key: &str) {
        self.ids.lock().unwrap().remove(key);
    }

    /// Files matching `q` (all pages).
    fn query(&self, q: &str) -> Result<Vec<Found>> {
        let mut out = Vec::new();
        let mut page: Option<String> = None;
        loop {
            let mut url = format!(
                "{}/drive/v3/files?q={}&pageSize=1000&spaces=drive&fields={}",
                self.base,
                enc(q),
                enc("nextPageToken,files(id,name,size,modifiedTime,createdTime,version,mimeType)")
            );
            if let Some(p) = &page {
                url.push_str(&format!("&pageToken={}", enc(p)));
            }
            let v = ok_json(http::send(Some(&*self.auth), "Drive: Liste", &|c| c.get(&url))?, "Google Drive")?;
            for f in v["files"].as_array().into_iter().flatten() {
                let name = f["name"].as_str().unwrap_or_default().to_string();
                let modified = http::rfc3339(f["modifiedTime"].as_str().unwrap_or_default());
                out.push(Found {
                    id: f["id"].as_str().unwrap_or_default().to_string(),
                    created: http::rfc3339(f["createdTime"].as_str().unwrap_or_default()),
                    entry: Entry {
                        name,
                        size: f["size"].as_str().and_then(|s| s.parse().ok()).or_else(|| f["size"].as_u64()).unwrap_or(0),
                        modified,
                        tag: format!("{}-{}", f["version"].as_str().map(str::to_string).unwrap_or_else(|| f["version"].to_string()), modified),
                    },
                });
            }
            match v["nextPageToken"].as_str() {
                // (A server handing out the same page again would keep this going for ever.)
                Some(p) if !p.is_empty() && page.as_deref() != Some(p) => page = Some(p.to_string()),
                _ => break,
            }
        }
        Ok(out)
    }

    fn quote(s: &str) -> String {
        s.replace('\\', "\\\\").replace('\'', "\\'")
    }

    /// The id of a folder ("" = the app folder), made if `create`.
    fn dir_id(&self, dir: &str, create: bool) -> Result<Option<String>> {
        if let Some(id) = self.cached(dir) {
            return Ok(Some(id));
        }
        let (parent, name) = if dir.is_empty() {
            ("root".to_string(), self.folder.clone())
        } else {
            match self.dir_id("", create)? {
                Some(p) => (p, dir.to_string()),
                None => return Ok(None),
            }
        };
        let mut found = self.query(&format!("name='{}' and '{}' in parents and trashed=false and mimeType='{FOLDER}'", Self::quote(&name), Self::quote(&parent)))?;
        found.sort_by(|a, b| (a.created, &a.id).cmp(&(b.created, &b.id)));
        if let Some(f) = found.first() {
            self.remember(dir, &f.id);
            return Ok(Some(f.id.clone()));
        }
        if !create {
            return Ok(None);
        }
        let url = format!("{}/drive/v3/files?fields=id", self.base);
        let body = json!({ "name": name, "mimeType": FOLDER, "parents": [parent] }).to_string();
        let v = ok_json(http::send(Some(&*self.auth), "Drive: Ordner anlegen", &|c| c.post(&url).header("content-type", "application/json").body(body.clone()))?, "Google Drive")?;
        let id = v["id"].as_str().ok_or_else(|| Error::Protocol("Drive: Ordner ohne id".into()))?.to_string();
        self.remember(dir, &id);
        Ok(Some(id))
    }

    /// The id of a file, if there is one (the newest of that name).
    fn file_id(&self, path: &str) -> Result<Option<String>> {
        if let Some(id) = self.cached(path) {
            return Ok(Some(id));
        }
        let (dir, name) = split(path)?;
        let Some(parent) = self.dir_id(dir, false)? else { return Ok(None) };
        let mut found = self.query(&format!("name='{}' and '{}' in parents and trashed=false and mimeType!='{FOLDER}'", Self::quote(name), Self::quote(&parent)))?;
        found.sort_by(|a, b| (b.entry.modified, &b.id).cmp(&(a.entry.modified, &a.id)));
        Ok(found.first().map(|f| {
            self.remember(path, &f.id);
            f.id.clone()
        }))
    }

    /// The account's e-mail address and name.
    pub fn account(&self) -> Result<(String, String)> {
        let url = format!("{}/drive/v3/about?fields={}", self.base, enc("user(emailAddress,displayName)"));
        let v = ok_json(http::send(Some(&*self.auth), "Drive: Konto", &|c| c.get(&url))?, "Google Drive")?;
        Ok((v["user"]["emailAddress"].as_str().unwrap_or_default().to_string(), v["user"]["displayName"].as_str().unwrap_or_default().to_string()))
    }

    fn create(&self, path: &str, data: &[u8]) -> Result<()> {
        let (dir, name) = split(path)?;
        let parent = self.dir_id(dir, true)?.ok_or_else(|| Error::Protocol("Drive: Ordner fehlt".into()))?;
        let meta = json!({ "name": name, "parents": [parent] }).to_string();
        let v = if data.len() <= SIMPLE_MAX {
            let boundary = format!("n0te{}", crate::crypto::random_token(12).replace(['-', '_'], "x"));
            let mut body = Vec::with_capacity(data.len() + meta.len() + 200);
            body.extend_from_slice(format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n--{boundary}\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
            body.extend_from_slice(data);
            body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
            let url = format!("{}/upload/drive/v3/files?uploadType=multipart&fields=id", self.base);
            let ct = format!("multipart/related; boundary={boundary}");
            ok_json(http::send(Some(&*self.auth), "Drive: hochladen", &|c| c.post(&url).header("content-type", ct.as_str()).body(body.clone()))?, "Google Drive")?
        } else {
            let url = format!("{}/upload/drive/v3/files?uploadType=resumable&fields=id", self.base);
            self.resumable(&url, "POST", Some(meta), data)?
        };
        if let Some(id) = v["id"].as_str() {
            self.remember(path, id);
        }
        Ok(())
    }

    /// Puts a new file there that anyone who knows its id can read without an account
    /// ([`read_shared`]). `path` has to be a new, random name: Drive shows it to the user, and
    /// the id says who wrote it to nobody but them. The answer is the id.
    pub fn publish(&self, path: &str, data: &[u8]) -> Result<String> {
        self.create(path, data)?;
        let id = self.cached(path).ok_or_else(|| Error::Protocol("Drive: Datei ohne id".into()))?;
        let url = format!("{}/drive/v3/files/{}/permissions?fields=id", self.base, enc(&id));
        let shared = http::send(Some(&*self.auth), "Drive: Link freigeben", &|c| c.post(&url).header("content-type", "application/json").body(r#"{"type":"anyone","role":"reader"}"#)).and_then(|r| ok_bytes(r, "Google Drive"));
        match shared {
            Ok(_) => Ok(id),
            Err(e) => {
                // Nobody could read it: it needn't lie there.
                let _ = self.delete(path);
                Err(e)
            }
        }
    }

    fn update(&self, id: &str, data: &[u8]) -> Result<reqwest::StatusCode> {
        if data.len() <= SIMPLE_MAX {
            let url = format!("{}/upload/drive/v3/files/{}?uploadType=media&fields=id", self.base, enc(id));
            let body = data.to_vec();
            let resp = http::send(Some(&*self.auth), "Drive: ersetzen", &|c| c.patch(&url).header("content-type", "application/octet-stream").body(body.clone()))?;
            let status = resp.status();
            if status == reqwest::StatusCode::NOT_FOUND {
                return Ok(status);
            }
            ok_bytes(resp, "Google Drive")?;
            Ok(status)
        } else {
            let url = format!("{}/upload/drive/v3/files/{}?uploadType=resumable&fields=id", self.base, enc(id));
            self.resumable(&url, "PATCH", None, data)?;
            Ok(reqwest::StatusCode::OK)
        }
    }

    /// A resumable upload in one go: start the session, then send the whole file.
    fn resumable(&self, url: &str, method: &str, meta: Option<String>, data: &[u8]) -> Result<Value> {
        let m = http::method(method);
        let start = http::send(Some(&*self.auth), "Drive: Upload beginnen", &|c| {
            let r = c.request(m.clone(), url).header("x-upload-content-type", "application/octet-stream").header("x-upload-content-length", data.len().to_string());
            match &meta {
                Some(j) => r.header("content-type", "application/json; charset=UTF-8").body(j.clone()),
                None => r.header("content-length", "0"),
            }
        })?;
        if !start.status().is_success() {
            let s = start.status();
            return Err(status_error(s, &start.bytes().unwrap_or_default(), "Google Drive"));
        }
        let session = start.headers().get("location").and_then(|v| v.to_str().ok()).ok_or_else(|| Error::Protocol("Drive: Upload ohne Adresse".into()))?.to_string();
        let body = data.to_vec();
        // The session URL carries its own authorisation.
        ok_json(http::send(None, "Drive: Upload", &|c| c.put(&session).header("content-type", "application/octet-stream").body(body.clone()))?, "Google Drive")
    }
}

/// Where files with a link are read without an account, and the way tried if that one fails.
pub const SHARED: [&str; 2] = ["https://drive.usercontent.google.com/download", "https://drive.google.com/uc"];

/// Reads a file someone else shared by its link, without any sign-in, into `out`: at most `max`
/// bytes. Google also answers with a web page (a warning, a limit, "sign in"); that is an error
/// here, as is anything longer. None: there is no such file (any more). `from`: [`SHARED`].
pub fn read_shared(from: &[&str], id: &str, max: u64, out: &mut dyn std::io::Write) -> Result<Option<u64>> {
    if id.len() < 8 || id.len() > 128 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(Error::Invalid("Drive: das ist keine Datei-id".into()));
    }
    let mut last = Error::Protocol("Drive: keine Adresse".into());
    for base in from {
        let url = format!("{base}?id={id}&export=download&confirm=t");
        let resp = match http::send(None, "Drive: geteilte Datei laden", &|c| c.get(&url)) {
            Ok(r) => r,
            Err(e) => {
                last = e;
                continue;
            }
        };
        let status = resp.status();
        if status == reqwest::StatusCode::NOT_FOUND || status == reqwest::StatusCode::GONE {
            return Ok(None);
        }
        let page = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|t| t.trim_start().to_ascii_lowercase().starts_with("text/html"));
        if !status.is_success() || page {
            last = Error::Net(format!("Google Drive: geteilte Datei nicht lesbar (HTTP {}{})", status.as_u16(), if page { ", eine Webseite" } else { "" }));
            continue;
        }
        if resp.content_length().is_some_and(|n| n > max) {
            return Err(Error::Invalid("Drive: Datei größer als angekündigt".into()));
        }
        // One byte more than allowed is enough to know.
        let n = std::io::copy(&mut std::io::Read::take(resp, max.saturating_add(1)), out)?;
        return if n > max { Err(Error::Invalid("Drive: Datei größer als angekündigt".into())) } else { Ok(Some(n)) };
    }
    Err(last)
}

impl Backend for GDrive {
    fn list(&self, dir: &str) -> Result<Vec<Entry>> {
        let Some(id) = self.dir_id(dir, false)? else { return Ok(Vec::new()) };
        let mut found = self.query(&format!("'{}' in parents and trashed=false and mimeType!='{FOLDER}'", Self::quote(&id)))?;
        // One entry per name: the newest (see the module comment).
        found.sort_by(|a, b| (&a.entry.name, b.entry.modified, &b.id).cmp(&(&b.entry.name, a.entry.modified, &a.id)));
        found.dedup_by(|b, a| a.entry.name == b.entry.name);
        for f in &found {
            let key = if dir.is_empty() { f.entry.name.clone() } else { format!("{dir}/{}", f.entry.name) };
            self.remember(&key, &f.id);
        }
        Ok(found.into_iter().map(|f| f.entry).collect())
    }

    fn get(&self, path: &str) -> Result<Option<Vec<u8>>> {
        for _ in 0..2 {
            let Some(id) = self.file_id(path)? else { return Ok(None) };
            let url = format!("{}/drive/v3/files/{}?alt=media", self.base, enc(&id));
            let resp = http::send(Some(&*self.auth), "Drive: laden", &|c| c.get(&url))?;
            if resp.status() == reqwest::StatusCode::NOT_FOUND {
                // Deleted meanwhile (or the remembered id is stale): look the name up again.
                self.forget(path);
                continue;
            }
            return ok_bytes(resp, "Google Drive").map(Some);
        }
        Ok(None)
    }

    fn put(&self, path: &str, data: &[u8]) -> Result<()> {
        split(path)?;
        if let Some(id) = self.file_id(path)? {
            if self.update(&id, data)? != reqwest::StatusCode::NOT_FOUND {
                return Ok(());
            }
            self.forget(path);
        }
        self.create(path, data)
    }

    fn delete(&self, path: &str) -> Result<()> {
        let Some(id) = self.file_id(path)? else { return Ok(()) };
        let url = format!("{}/drive/v3/files/{}", self.base, enc(&id));
        let resp = http::send(Some(&*self.auth), "Drive: löschen", &|c| c.delete(&url))?;
        self.forget(path);
        if resp.status().is_success() || resp.status() == reqwest::StatusCode::NOT_FOUND {
            Ok(())
        } else {
            let s = resp.status();
            Err(status_error(s, &resp.bytes().unwrap_or_default(), "Google Drive"))
        }
    }

    fn put_new(&self, path: &str, data: &[u8]) -> Result<bool> {
        // Drive can't create "only if absent": create, then look again without memory; of two
        // files with the name the oldest wins on every device, and the loser removes its own.
        let (dir, name) = split(path)?;
        self.forget(path);
        if self.file_id(path)?.is_some() {
            return Ok(false);
        }
        self.create(path, data)?;
        let mine = self.cached(path);
        let parent = self.dir_id(dir, false)?.ok_or_else(|| Error::Protocol("Drive: Ordner fehlt".into()))?;
        let mut all = self.query(&format!("name='{}' and '{}' in parents and trashed=false and mimeType!='{FOLDER}'", Self::quote(name), Self::quote(&parent)))?;
        all.sort_by(|a, b| (a.created, &a.id).cmp(&(b.created, &b.id)));
        match (all.first(), mine) {
            (Some(first), Some(mine)) if first.id != mine => {
                let url = format!("{}/drive/v3/files/{}", self.base, enc(&mine));
                let _ = http::send(Some(&*self.auth), "Drive: doppelte Datei löschen", &|c| c.delete(&url));
                self.remember(path, &first.id);
                Ok(false)
            }
            _ => Ok(true),
        }
    }

    fn exists(&self, path: &str) -> Result<bool> {
        self.forget(path);
        Ok(self.file_id(path)?.is_some())
    }

    fn quota(&self) -> Result<Option<Quota>> {
        let url = format!("{}/drive/v3/about?fields={}", self.base, enc("storageQuota(limit,usage)"));
        let v = ok_json(http::send(Some(&*self.auth), "Drive: Speicher", &|c| c.get(&url))?, "Google Drive")?;
        let num = |p: &str| v.pointer(p).and_then(|x| x.as_str().and_then(|s| s.parse().ok()).or_else(|| x.as_u64()));
        Ok(match (num("/storageQuota/usage"), num("/storageQuota/limit")) {
            (Some(used), Some(total)) => Some(Quota { used, total }),
            // No limit (some Workspace accounts): show the use only.
            (Some(used), None) => Some(Quota { used, total: 0 }),
            _ => None,
        })
    }
}
