//! Signing in to Google and Microsoft: OAuth 2 with PKCE and a loopback redirect, the same on
//! every platform. n0te listens on 127.0.0.1 (a random port), the platform opens the sign-in
//! page (desktop: the browser; Android: a browser tab; iPad: the sign-in sheet), and the
//! provider sends the browser back to n0te's listener with a one-time code, which n0te trades
//! for tokens. On phones and tablets the listener's answer sends the browser on to
//! `n0te://cloud-done`, which brings the app back to the front (and closes the iPad's sheet).
//!
//! The refresh token is kept (see [`crate::manager`]) so the user signs in once.
//!
//! Client ids: Google and Microsoft need an app registration (docs/cloud.md). The ids come from
//! the environment (`N0TE_GOOGLE_CLIENT_ID`, `N0TE_GOOGLE_CLIENT_SECRET`,
//! `N0TE_ONEDRIVE_CLIENT_ID`), else `<config>/cloud-clients.json`, else the build (the same
//! variables at compile time; the release workflow sets them).

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::Digest;

use crate::backend::http::{self, dec, enc, form};
use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Google,
    OneDrive,
    /// A folder on the device (iCloud Drive on the iPad, any folder on a computer).
    Folder,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "google" | "gdrive" => Some(Kind::Google),
            "onedrive" | "microsoft" => Some(Kind::OneDrive),
            "folder" | "icloud" => Some(Kind::Folder),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Google => "google",
            Kind::OneDrive => "onedrive",
            Kind::Folder => "folder",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Google => "Google Drive",
            Kind::OneDrive => "OneDrive",
            Kind::Folder if cfg!(target_os = "ios") => "iCloud Drive",
            Kind::Folder => "Ordner",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Provider {
    pub kind: Kind,
    pub auth_url: String,
    pub token_url: String,
    pub client_id: String,
    pub client_secret: Option<String>,
    pub scope: String,
    /// "127.0.0.1" (Google) or "localhost" (Microsoft registers `http://localhost`).
    pub host: &'static str,
    pub extra: Vec<(String, String)>,
}

#[derive(Deserialize, Default)]
struct ClientFile {
    #[serde(default)]
    google: Option<ClientIds>,
    #[serde(default)]
    onedrive: Option<ClientIds>,
}

#[derive(Deserialize, Default, Clone)]
struct ClientIds {
    id: String,
    #[serde(default)]
    secret: Option<String>,
}

fn client_ids(kind: Kind) -> Option<ClientIds> {
    let (id_var, secret_var, built_id, built_secret) = match kind {
        Kind::Google => ("N0TE_GOOGLE_CLIENT_ID", "N0TE_GOOGLE_CLIENT_SECRET", option_env!("N0TE_GOOGLE_CLIENT_ID"), option_env!("N0TE_GOOGLE_CLIENT_SECRET")),
        Kind::OneDrive => ("N0TE_ONEDRIVE_CLIENT_ID", "", option_env!("N0TE_ONEDRIVE_CLIENT_ID"), None),
        Kind::Folder => return None,
    };
    let nonempty = |s: String| Some(s.trim().to_string()).filter(|s| !s.is_empty());
    if let Some(id) = std::env::var(id_var).ok().and_then(nonempty) {
        return Some(ClientIds { id, secret: std::env::var(secret_var).ok().and_then(nonempty) });
    }
    let file: ClientFile = std::fs::read(n0te_platform::paths::config_dir().join("cloud-clients.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let from_file = match kind {
        Kind::Google => file.google,
        _ => file.onedrive,
    };
    if let Some(c) = from_file.filter(|c| !c.id.trim().is_empty()) {
        return Some(c);
    }
    built_id.map(str::to_string).and_then(nonempty).map(|id| ClientIds { id, secret: built_secret.map(str::to_string).and_then(nonempty) })
}

/// The provider for `kind`, if this build knows its client id.
pub fn provider(kind: Kind) -> Option<Provider> {
    let mut p = known_provider(kind)?;
    // Tests: sign-in and token endpoints on a local fake server ("<auth url>|<token url>").
    // Only this machine's loopback: never a way to send tokens and the secret elsewhere.
    let local = |u: &str| u.starts_with("http://127.0.0.1:") || u.starts_with("http://localhost:");
    if let Ok(v) = std::env::var("N0TE_OAUTH_TEST_ENDPOINTS")
        && let Some((auth, token)) = v.split_once('|')
        && local(auth)
        && local(token)
    {
        p.auth_url = auth.to_string();
        p.token_url = token.to_string();
    }
    Some(p)
}

fn known_provider(kind: Kind) -> Option<Provider> {
    let ids = client_ids(kind)?;
    Some(match kind {
        Kind::Google => Provider {
            kind,
            auth_url: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token_url: "https://oauth2.googleapis.com/token".into(),
            client_id: ids.id,
            client_secret: ids.secret,
            scope: "https://www.googleapis.com/auth/drive.file openid email profile".into(),
            host: "127.0.0.1",
            // A refresh token every time (else only at the very first consent).
            extra: vec![("access_type".into(), "offline".into()), ("prompt".into(), "consent select_account".into())],
        },
        Kind::OneDrive => Provider {
            kind,
            auth_url: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize".into(),
            token_url: "https://login.microsoftonline.com/common/oauth2/v2.0/token".into(),
            client_id: ids.id,
            client_secret: None,
            scope: "Files.ReadWrite.AppFolder User.Read offline_access openid email profile".into(),
            host: "localhost",
            extra: vec![("prompt".into(), "select_account".into())],
        },
        Kind::Folder => return None,
    })
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Token {
    pub access: String,
    pub refresh: String,
    /// Unix seconds when `access` runs out (a minute early).
    pub expires: u64,
    /// The account's e-mail address (from the sign-in, if the provider says).
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub name: String,
}

/// A sign-in in progress: open [`Pending::url`], then [`Pending::wait`].
pub struct Pending {
    listeners: Vec<TcpListener>,
    verifier: String,
    state: String,
    redirect: String,
    provider: Provider,
    pub url: String,
}

pub fn begin(provider: Provider) -> Result<Pending> {
    let v4 = TcpListener::bind("127.0.0.1:0")?;
    let port = v4.local_addr()?.port();
    let mut listeners = vec![v4];
    // "localhost" may reach ::1 first in some browsers.
    if provider.host == "localhost"
        && let Ok(v6) = TcpListener::bind(("::1", port))
    {
        listeners.push(v6);
    }
    for l in &listeners {
        l.set_nonblocking(true)?;
    }
    let verifier = crate::crypto::random_token(48);
    let challenge = data_encoding::BASE64URL_NOPAD.encode(&sha2::Sha256::digest(verifier.as_bytes()));
    let state = crate::crypto::random_token(16);
    let redirect = format!("http://{}:{port}/", provider.host);
    let mut pairs: Vec<(&str, &str)> = vec![
        ("client_id", &provider.client_id),
        ("redirect_uri", &redirect),
        ("response_type", "code"),
        ("scope", &provider.scope),
        ("state", &state),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ];
    for (k, v) in &provider.extra {
        pairs.push((k, v));
    }
    let url = format!("{}?{}", provider.auth_url, form(&pairs));
    n0te_platform::diag::log("cloud", format!("Anmeldung bei {} begonnen (Rückkehr an Port {port})", provider.kind.label()));
    Ok(Pending { listeners, verifier, state, redirect, provider, url })
}

impl Pending {
    /// Waits for the browser to come back (until `timeout` or `cancel`), then trades the code
    /// for tokens.
    pub fn wait(self, timeout: Duration, cancel: &AtomicBool) -> Result<Token> {
        let deadline = Instant::now() + timeout;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            if Instant::now() > deadline {
                return Err(Error::Auth("Anmeldung nicht abgeschlossen (Zeit abgelaufen)".into()));
            }
            let mut got = None;
            for l in &self.listeners {
                if let Ok((conn, _)) = l.accept() {
                    got = Some(conn);
                    break;
                }
            }
            let Some(conn) = got else {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            match self.answer(conn) {
                Some(Ok(code)) => return exchange(&self.provider, &code, &self.verifier, &self.redirect),
                Some(Err(e)) => return Err(e),
                None => continue, // favicon or something else: keep waiting
            }
        }
    }

    /// Reads one request; Some(code) for the redirect, Some(error) if the user said no or the
    /// state doesn't match, None for anything else.
    fn answer(&self, conn: TcpStream) -> Option<Result<String>> {
        let _ = conn.set_nonblocking(false);
        let _ = conn.set_read_timeout(Some(Duration::from_secs(5)));
        let mut reader = BufReader::new(conn.try_clone().ok()?);
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        // Drain the headers.
        let mut h = String::new();
        while reader.read_line(&mut h).ok()? > 2 {
            h.clear();
        }
        let target = line.split_whitespace().nth(1)?.to_string();
        let (path, query) = target.split_once('?').unwrap_or((&target, ""));
        let mut conn = conn;
        if path != "/" {
            let _ = conn.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return None;
        }
        let param = |k: &str| query.split('&').find_map(|kv| kv.split_once('=').filter(|(a, _)| *a == k).map(|(_, v)| dec(v)));
        if param("state").as_deref() != Some(self.state.as_str()) {
            // Not the provider's answer to this sign-in (another page, another program, a
            // forgery): answered, ignored; the sign-in goes on waiting for the real one.
            let body = "n0te: unbekannte Anfrage";
            let _ = conn.write_all(format!("HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
            n0te_platform::diag::log("cloud", "Anmeldung: Anfrage ohne passenden state ignoriert");
            return None;
        }
        let result = if let Some(err) = param("error") {
            Err(if err == "access_denied" { Error::Cancelled } else { Error::Auth(format!("Anmeldung abgelehnt: {err} {}", param("error_description").unwrap_or_default())) })
        } else if let Some(code) = param("code") {
            Ok(code)
        } else {
            Err(Error::Auth("Anmeldung: keine Antwort vom Anbieter".into()))
        };
        let ok = result.is_ok();
        let mobile = cfg!(any(target_os = "android", target_os = "ios"));
        let response = if mobile {
            // Back to the app: at once (the iPad's sign-in sheet closes on it), and a button for
            // browsers that don't follow a page to an app by themselves.
            let back = format!("n0te://cloud-done?ok={}", u8::from(ok));
            let body = format!(
                "<!DOCTYPE html><html><head><meta charset=utf-8><meta name=viewport content='width=device-width'><meta http-equiv=refresh content='0;url={back}'><title>n0te</title></head>\
                 <body style='font:18px system-ui;background:#111114;color:#e9e9ee;display:flex;align-items:center;justify-content:center;height:90vh;text-align:center'>\
                 <div><div style='font-size:42px;color:{}'>{}</div><p>{}</p><p><a href='{back}' style='display:inline-block;padding:14px 26px;border-radius:12px;background:#D71921;color:#fff;text-decoration:none'>Zurück zu n0te</a></p></div>\
                 <script>location.href='{back}'</script></body></html>",
                if ok { "#3ccf7a" } else { "#D71921" },
                if ok { "✓" } else { "✕" },
                if ok { "Verbunden." } else { "Die Anmeldung hat nicht geklappt." }
            );
            format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
        } else {
            let (title, text) = if ok {
                ("Verbunden", "n0te ist mit deiner Cloud verbunden. Du kannst dieses Fenster schließen und zu n0te zurückkehren.<br><small>n0te is connected to your cloud. You can close this window.</small>")
            } else {
                ("Nicht verbunden", "Die Anmeldung hat nicht geklappt. Versuche es in n0te noch einmal.<br><small>Signing in didn't work. Please try again in n0te.</small>")
            };
            let body = format!(
                "<!DOCTYPE html><html><head><meta charset=utf-8><meta name=viewport content='width=device-width'><title>n0te – {title}</title></head>\
                 <body style='font:16px system-ui;background:#111114;color:#e9e9ee;display:flex;align-items:center;justify-content:center;height:90vh'>\
                 <div style='max-width:460px;text-align:center'><div style='font-size:42px;color:{}'>{}</div><h2>{title}</h2><p>{text}</p></div></body></html>",
                if ok { "#3ccf7a" } else { "#D71921" },
                if ok { "✓" } else { "✕" }
            );
            format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
        };
        let _ = conn.write_all(response.as_bytes());
        let _ = conn.flush();
        Some(result)
    }
}

/// Trades a sign-in code for tokens.
pub fn exchange(p: &Provider, code: &str, verifier: &str, redirect: &str) -> Result<Token> {
    let mut pairs = vec![("grant_type", "authorization_code"), ("code", code), ("redirect_uri", redirect), ("client_id", p.client_id.as_str()), ("code_verifier", verifier)];
    if let Some(s) = &p.client_secret {
        pairs.push(("client_secret", s));
    }
    let tok = token_request(p, &form(&pairs), "Anmeldung abschließen")?;
    if tok.refresh.is_empty() {
        return Err(Error::Auth("Der Anbieter hat keinen dauerhaften Zugang gegeben".into()));
    }
    n0te_platform::diag::log("cloud", format!("Angemeldet bei {} ({})", p.kind.label(), mask_email(&tok.email)));
    Ok(tok)
}

/// A new access token for a refresh token. Providers may hand out a new refresh token too
/// (Microsoft does); otherwise the old one stays.
pub fn refresh(p: &Provider, refresh_token: &str) -> Result<Token> {
    let mut pairs = vec![("grant_type", "refresh_token"), ("refresh_token", refresh_token), ("client_id", p.client_id.as_str())];
    if let Some(s) = &p.client_secret {
        pairs.push(("client_secret", s));
    }
    if p.kind == Kind::OneDrive {
        pairs.push(("scope", p.scope.as_str()));
    }
    let mut tok = token_request(p, &form(&pairs), "Zugang erneuern")?;
    if tok.refresh.is_empty() {
        tok.refresh = refresh_token.to_string();
    }
    Ok(tok)
}

fn token_request(p: &Provider, body: &str, what: &str) -> Result<Token> {
    let url = p.token_url.clone();
    let body = body.to_string();
    let resp = http::send(None, what, &|c| c.post(&url).header("content-type", "application/x-www-form-urlencoded").body(body.clone()))?;
    let status = resp.status();
    let bytes = resp.bytes().map_err(|e| Error::Net(e.to_string()))?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
    if !status.is_success() {
        let err = v["error"].as_str().unwrap_or_default();
        // invalid_grant: the refresh token was revoked or ran out: sign in again.
        return Err(Error::Auth(format!("{what}: {} {}", if err.is_empty() { status.as_str() } else { err }, v["error_description"].as_str().unwrap_or_default())));
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let claims = v["id_token"].as_str().map(jwt_claims).unwrap_or_default();
    Ok(Token {
        access: v["access_token"].as_str().ok_or_else(|| Error::Auth(format!("{what}: kein Zugangstoken")))?.to_string(),
        refresh: v["refresh_token"].as_str().unwrap_or_default().to_string(),
        expires: now + v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(60),
        email: claims["email"].as_str().or_else(|| claims["preferred_username"].as_str()).unwrap_or_default().to_string(),
        name: claims["name"].as_str().unwrap_or_default().to_string(),
    })
}

/// The claims of an ID token (only shown to the user, so its signature needn't be checked: it
/// came straight from the provider over TLS).
fn jwt_claims(jwt: &str) -> serde_json::Value {
    jwt.split('.')
        .nth(1)
        .and_then(|p| data_encoding::BASE64URL_NOPAD.decode(p.trim_end_matches('=').as_bytes()).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// "a…@gmail.com": enough to recognise an account in a shared record.
pub fn mask_email(e: &str) -> String {
    match e.split_once('@') {
        Some((user, domain)) => format!("{}…@{domain}", user.chars().next().map(String::from).unwrap_or_default()),
        None if e.is_empty() => String::new(),
        None => "…".into(),
    }
}

/// `enc` for callers building URLs by hand.
pub fn url_encode(s: &str) -> String {
    enc(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claims_and_masks() {
        let payload = data_encoding::BASE64URL_NOPAD.encode(br#"{"email":"anna@example.org","name":"Anna"}"#);
        let c = jwt_claims(&format!("h.{payload}.sig"));
        assert_eq!(c["email"], "anna@example.org");
        assert_eq!(jwt_claims("garbage"), serde_json::Value::Null);
        assert_eq!(mask_email("anna@example.org"), "a…@example.org");
        assert_eq!(mask_email(""), "");
    }

    #[test]
    fn kinds_parse() {
        for k in [Kind::Google, Kind::OneDrive, Kind::Folder] {
            assert_eq!(Kind::parse(k.as_str()), Some(k));
        }
        assert_eq!(Kind::parse("icloud"), Some(Kind::Folder));
        assert_eq!(Kind::parse("dropbox"), None);
    }
}
