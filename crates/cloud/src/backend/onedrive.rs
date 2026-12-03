//! OneDrive through Microsoft Graph, in the app's own folder (`Apps/n0te`, scope
//! `Files.ReadWrite.AppFolder`: n0te sees nothing else of the drive). Graph addresses items by
//! path, so this is a thin layer; files above 4 MB go up in an upload session.

use std::sync::Arc;

use serde_json::json;

use super::http::{self, TokenSource, enc, ok_bytes, ok_json, status_error};
use super::{Backend, Entry, Quota, split};
use crate::{Error, Result};

/// Graph's limit for a simple upload is 4 MB.
const SIMPLE_MAX: usize = 4 << 20;
/// Upload session chunks: a multiple of 320 KiB, as Graph wants.
const CHUNK: usize = 32 * 320 * 1024;

pub struct OneDrive {
    /// `https://graph.microsoft.com/v1.0`
    base: String,
    auth: Arc<dyn TokenSource>,
}

impl OneDrive {
    pub fn new(auth: Arc<dyn TokenSource>) -> Self {
        Self::with_base("https://graph.microsoft.com/v1.0", auth)
    }

    pub fn with_base(base: &str, auth: Arc<dyn TokenSource>) -> Self {
        OneDrive { base: base.trim_end_matches('/').to_string(), auth }
    }

    fn item(&self, path: &str) -> String {
        let p: Vec<String> = path.split('/').map(enc).collect();
        format!("{}/me/drive/special/approot:/{}:", self.base, p.join("/"))
    }

    /// The account's e-mail address (or sign-in name) and display name.
    pub fn account(&self) -> Result<(String, String)> {
        let url = format!("{}/me?$select=displayName,mail,userPrincipalName", self.base);
        let v = ok_json(http::send(Some(&*self.auth), "OneDrive: Konto", &|c| c.get(&url))?, "OneDrive")?;
        let mail = v["mail"].as_str().filter(|s| !s.is_empty()).or_else(|| v["userPrincipalName"].as_str()).unwrap_or_default();
        Ok((mail.to_string(), v["displayName"].as_str().unwrap_or_default().to_string()))
    }

    /// Makes the app folder's subfolder `name` (fine if it is there).
    pub fn ensure_dir(&self, name: &str) -> Result<()> {
        let url = format!("{}/me/drive/special/approot/children", self.base);
        let body = json!({ "name": name, "folder": {}, "@microsoft.graph.conflictBehavior": "fail" }).to_string();
        let resp = http::send(Some(&*self.auth), "OneDrive: Ordner anlegen", &|c| c.post(&url).header("content-type", "application/json").body(body.clone()))?;
        let s = resp.status();
        if s.is_success() || s == reqwest::StatusCode::CONFLICT {
            Ok(())
        } else {
            Err(status_error(s, &resp.bytes().unwrap_or_default(), "OneDrive"))
        }
    }

    fn session_upload(&self, path: &str, data: &[u8]) -> Result<()> {
        let url = format!("{}/createUploadSession", self.item(path));
        let body = json!({ "item": { "@microsoft.graph.conflictBehavior": "replace" } }).to_string();
        let v = ok_json(http::send(Some(&*self.auth), "OneDrive: Upload beginnen", &|c| c.post(&url).header("content-type", "application/json").body(body.clone()))?, "OneDrive")?;
        let upload = v["uploadUrl"].as_str().ok_or_else(|| Error::Protocol("OneDrive: Upload ohne Adresse".into()))?.to_string();
        let total = data.len();
        let mut start = 0;
        while start < total {
            let end = (start + CHUNK).min(total);
            let chunk = data[start..end].to_vec();
            let range = format!("bytes {start}-{}/{total}", end - 1);
            // The upload URL carries its own authorisation (Graph refuses a bearer token there).
            let resp = http::send(None, "OneDrive: Upload", &|c| c.put(&upload).header("content-range", range.as_str()).body(chunk.clone()))?;
            let s = resp.status();
            if !s.is_success() {
                return Err(status_error(s, &resp.bytes().unwrap_or_default(), "OneDrive"));
            }
            start = end;
        }
        Ok(())
    }
}

impl Backend for OneDrive {
    fn list(&self, dir: &str) -> Result<Vec<Entry>> {
        if dir.contains(['/', '\\']) {
            return Err(Error::Invalid(format!("Ordner {dir:?}")));
        }
        let select = "$select=name,size,lastModifiedDateTime,eTag,file&$top=999";
        let mut url = if dir.is_empty() {
            format!("{}/me/drive/special/approot/children?{select}", self.base)
        } else {
            format!("{}/children?{select}", self.item(dir))
        };
        let mut out = Vec::new();
        loop {
            let resp = http::send(Some(&*self.auth), "OneDrive: Liste", &|c| c.get(&url))?;
            if resp.status() == reqwest::StatusCode::NOT_FOUND {
                return Ok(out);
            }
            let v = ok_json(resp, "OneDrive")?;
            for it in v["value"].as_array().into_iter().flatten() {
                if it.get("file").is_none() {
                    continue; // a folder
                }
                out.push(Entry {
                    name: it["name"].as_str().unwrap_or_default().to_string(),
                    size: it["size"].as_u64().unwrap_or(0),
                    modified: http::rfc3339(it["lastModifiedDateTime"].as_str().unwrap_or_default()),
                    tag: it["eTag"].as_str().unwrap_or_default().to_string(),
                });
            }
            match v["@odata.nextLink"].as_str() {
                Some(next) => url = next.to_string(),
                None => break,
            }
        }
        Ok(out)
    }

    fn get(&self, path: &str) -> Result<Option<Vec<u8>>> {
        split(path)?;
        let url = format!("{}/content", self.item(path));
        let resp = http::send(Some(&*self.auth), "OneDrive: laden", &|c| c.get(&url))?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        ok_bytes(resp, "OneDrive").map(Some)
    }

    fn put(&self, path: &str, data: &[u8]) -> Result<()> {
        split(path)?;
        if data.len() > SIMPLE_MAX {
            return self.session_upload(path, data);
        }
        let url = format!("{}/content?@microsoft.graph.conflictBehavior=replace", self.item(path));
        let body = data.to_vec();
        ok_bytes(http::send(Some(&*self.auth), "OneDrive: hochladen", &|c| c.put(&url).header("content-type", "application/octet-stream").body(body.clone()))?, "OneDrive")?;
        Ok(())
    }

    fn delete(&self, path: &str) -> Result<()> {
        split(path)?;
        let url = self.item(path);
        let resp = http::send(Some(&*self.auth), "OneDrive: löschen", &|c| c.delete(&url))?;
        let s = resp.status();
        if s.is_success() || s == reqwest::StatusCode::NOT_FOUND {
            Ok(())
        } else {
            Err(status_error(s, &resp.bytes().unwrap_or_default(), "OneDrive"))
        }
    }

    fn put_new(&self, path: &str, data: &[u8]) -> Result<bool> {
        split(path)?;
        if data.len() > SIMPLE_MAX {
            // (Only small files are made this way: vault.json.)
            if self.exists(path)? {
                return Ok(false);
            }
            self.session_upload(path, data)?;
            return Ok(true);
        }
        let url = format!("{}/content?@microsoft.graph.conflictBehavior=fail", self.item(path));
        let body = data.to_vec();
        let resp = http::send(Some(&*self.auth), "OneDrive: anlegen", &|c| c.put(&url).header("content-type", "application/octet-stream").body(body.clone()))?;
        let s = resp.status();
        if s == reqwest::StatusCode::CONFLICT {
            return Ok(false);
        }
        ok_bytes(resp, "OneDrive")?;
        Ok(true)
    }

    fn exists(&self, path: &str) -> Result<bool> {
        split(path)?;
        let url = format!("{}?$select=id", self.item(path));
        let resp = http::send(Some(&*self.auth), "OneDrive: gibt es", &|c| c.get(&url))?;
        match resp.status() {
            reqwest::StatusCode::NOT_FOUND => Ok(false),
            s if s.is_success() => Ok(true),
            s => Err(status_error(s, &resp.bytes().unwrap_or_default(), "OneDrive")),
        }
    }

    fn quota(&self) -> Result<Option<Quota>> {
        let url = format!("{}/me/drive?$select=quota", self.base);
        let v = ok_json(http::send(Some(&*self.auth), "OneDrive: Speicher", &|c| c.get(&url))?, "OneDrive")?;
        Ok(match (v.pointer("/quota/used").and_then(|x| x.as_u64()), v.pointer("/quota/total").and_then(|x| x.as_u64())) {
            (Some(used), Some(total)) => Some(Quota { used, total }),
            _ => None,
        })
    }
}
