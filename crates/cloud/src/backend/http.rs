//! HTTPS for the cloud providers: one client (rustls with the Mozilla roots built in, the same
//! on every platform), retries with backoff for the errors that pass (rate limits, 5xx, a
//! dropped connection), a fresh token after a 401, and a line in the test-mode record for every
//! request (method, path, status, time, size: never a header, token or body).

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::{Method, StatusCode};

use crate::{Error, Result};

/// Gives access tokens for an account (refreshing them when they run out).
pub trait TokenSource: Send + Sync {
    /// A valid access token.
    fn token(&self) -> Result<String>;
    /// The token just failed (401): the next [`TokenSource::token`] must be a new one.
    fn invalidate(&self);
}

/// A fixed token (tests).
pub struct Fixed(pub String);

impl TokenSource for Fixed {
    fn token(&self) -> Result<String> {
        Ok(self.0.clone())
    }
    fn invalidate(&self) {}
}

/// TLS as n0te does it everywhere: rustls with ring, Mozilla's roots built in.
pub fn tls() -> rustls::ClientConfig {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .expect("TLS versions")
        .with_root_certificates(roots)
        .with_no_client_auth()
}

pub fn client() -> &'static Client {
    static C: OnceLock<Client> = OnceLock::new();
    C.get_or_init(|| {
        Client::builder()
            .user_agent(concat!("n0te/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(300))
            .tls_backend_preconfigured(tls())
            .build()
            .expect("HTTP client")
    })
}

/// What the test-mode record shows of a URL: no query values (they may name files or carry
/// codes), no host for long upload URLs.
fn shown(url: &str) -> String {
    let no_query = url.split('?').next().unwrap_or(url);
    let path = no_query.splitn(4, '/').nth(3).map(|p| format!("/{p}")).unwrap_or_else(|| no_query.to_string());
    if path.len() > 120 { format!("{}…", &path[..120]) } else { path }
}

/// Sends a request built by `make` (called again for every attempt), with the account's token
/// unless `auth` is None. Retries rate limits, server errors and dropped connections (up to
/// four attempts, waiting 1, 3, 9 s or what the server asks, at most 30 s); after a 401 it asks
/// for a new token once. Returns the response (any status: callers decide what 404 means).
pub fn send(auth: Option<&dyn TokenSource>, what: &str, make: &dyn Fn(&Client) -> RequestBuilder) -> Result<Response> {
    let mut refreshed = false;
    let mut attempt = 0u32;
    loop {
        attempt += 1;
        let mut req = make(client());
        if let Some(a) = auth {
            req = req.bearer_auth(a.token()?);
        }
        let started = Instant::now();
        let built = req.build().map_err(|e| Error::Net(e.to_string()))?;
        let (method, url) = (built.method().clone(), shown(built.url().as_str()));
        let size = built.body().and_then(|b| b.as_bytes()).map(|b| b.len()).unwrap_or(0);
        let result = client().execute(built);
        let ms = started.elapsed().as_millis();
        match result {
            Ok(resp) => {
                let status = resp.status();
                n0te_platform::diag::log("http", format!("{what}: {method} {url} → {} in {ms} ms ({size} B hoch)", status.as_u16()));
                if status == StatusCode::UNAUTHORIZED && auth.is_some() && !refreshed {
                    refreshed = true;
                    auth.unwrap().invalidate();
                    continue;
                }
                let retry = status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() || (status == StatusCode::FORBIDDEN && is_rate_limit(&resp));
                if retry && attempt < 4 {
                    let wait = resp
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|s| s.trim().parse::<u64>().ok())
                        .unwrap_or(3u64.pow(attempt - 1))
                        .min(30);
                    std::thread::sleep(Duration::from_secs(wait));
                    continue;
                }
                return Ok(resp);
            }
            Err(e) => {
                n0te_platform::diag::error("http", format!("{what}: {method} {url} → {e} nach {ms} ms"));
                if attempt < 4 && (e.is_timeout() || e.is_connect() || e.is_request() || e.is_body()) {
                    std::thread::sleep(Duration::from_secs(3u64.pow(attempt - 1)));
                    continue;
                }
                return Err(Error::Net(friendly(&e)));
            }
        }
    }
}

/// Google answers some rate limits with 403 and a reason in the body; the body is gone once
/// read, so only the header-visible case counts (Drive also sends 429 for most).
fn is_rate_limit(resp: &Response) -> bool {
    resp.headers().get("x-ratelimit-remaining").is_some_and(|v| v == "0")
}

fn friendly(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "Zeitüberschreitung (keine Verbindung?)".into()
    } else if e.is_connect() {
        "keine Verbindung zum Server".into()
    } else {
        e.to_string()
    }
}

/// The body of a response that should be a success, or an error with the status and the
/// provider's message.
pub fn ok_bytes(resp: Response, what: &str) -> Result<Vec<u8>> {
    let status = resp.status();
    let body = resp.bytes().map_err(|e| Error::Net(e.to_string()))?.to_vec();
    if status.is_success() {
        Ok(body)
    } else {
        Err(status_error(status, &body, what))
    }
}

pub fn ok_json(resp: Response, what: &str) -> Result<serde_json::Value> {
    let b = ok_bytes(resp, what)?;
    serde_json::from_slice(&b).map_err(|e| Error::Protocol(format!("{what}: {e}")))
}

pub fn status_error(status: StatusCode, body: &[u8], what: &str) -> Error {
    let msg = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.pointer("/error_description"))
                .or_else(|| v.pointer("/error"))
                .and_then(|m| m.as_str().map(str::to_string))
        })
        .unwrap_or_else(|| String::from_utf8_lossy(&body[..body.len().min(200)]).into_owned());
    match status.as_u16() {
        401 => Error::Auth(format!("{what}: Anmeldung abgelaufen – bitte neu verbinden ({msg})")),
        403 => Error::Auth(format!("{what}: kein Zugriff ({msg})")),
        507 => Error::Full(format!("{what}: Cloud-Speicher voll")),
        _ if msg.contains("storageQuotaExceeded") || msg.contains("quotaLimitReached") => Error::Full(format!("{what}: Cloud-Speicher voll")),
        _ => Error::Net(format!("{what}: HTTP {} {msg}", status.as_u16())),
    }
}

pub fn method(m: &str) -> Method {
    Method::from_bytes(m.as_bytes()).expect("valid method")
}

/// Percent-encodes everything but unreserved characters (RFC 3986).
pub fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// `key=value&…`, encoded.
pub fn form(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&")
}

/// Decodes `%XX` and `+` (query strings).
pub fn dec(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Unix seconds of an RFC 3339 time ("2026-12-03T22:10:05.123Z", "…+01:00"); 0 if unreadable.
pub fn rfc3339(s: &str) -> u64 {
    let b = s.as_bytes();
    if b.len() < 19 {
        return 0;
    }
    let num = |r: std::ops::Range<usize>| s.get(r).and_then(|x| x.parse::<i64>().ok());
    let (Some(y), Some(mo), Some(d), Some(h), Some(mi), Some(se)) = (num(0..4), num(5..7), num(8..10), num(11..13), num(14..16), num(17..19)) else { return 0 };
    // Days from civil (Howard Hinnant's algorithm).
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (mo + if mo > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let mut t = days * 86_400 + h * 3600 + mi * 60 + se;
    // A zone offset after the seconds (and their fraction). (`get`: never a panic on odd bytes.)
    let rest = s.get(19..).unwrap_or("");
    let rest = rest.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    if let Some(sign @ ('+' | '-')) = rest.chars().next()
        && let (Some(Ok(oh)), Some(Ok(om))) = (rest.get(1..3).map(str::parse::<i64>), rest.get(4..6).map(str::parse::<i64>))
    {
        let off = oh * 3600 + om * 60;
        t += if sign == '+' { -off } else { off };
    }
    t.max(0) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoding_round_trips() {
        assert_eq!(enc("name='x' and 'p' in parents"), "name%3D%27x%27%20and%20%27p%27%20in%20parents");
        assert_eq!(dec("a%20b+c%2Fd"), "a b c/d");
        assert_eq!(dec("bad%zz%"), "bad%zz%");
        assert_eq!(dec(&enc("ä ö/ü?&=")), "ä ö/ü?&=");
        assert_eq!(form(&[("a", "1 2"), ("b", "x&y")]), "a=1%202&b=x%26y");
    }

    #[test]
    fn rfc3339_times() {
        assert_eq!(rfc3339("1970-01-01T00:00:00Z"), 0);
        assert_eq!(rfc3339("2026-12-03T22:10:05.123Z"), 1_796_335_805);
        assert_eq!(rfc3339("2026-12-03T23:10:05+01:00"), 1_796_335_805);
        assert_eq!(rfc3339("2000-02-29T12:00:00Z"), 951_825_600);
        assert_eq!(rfc3339("garbage"), 0);
        assert_eq!(rfc3339("2026-12-03T22:10:05ü+0"), 1_796_335_805, "odd bytes after the seconds: no panic");
        assert_eq!(rfc3339("2026-12-03T22:10:0ü"), 0);
    }

    #[test]
    fn urls_are_shown_without_queries() {
        assert_eq!(shown("https://www.googleapis.com/drive/v3/files?q=secret&x=1"), "/drive/v3/files");
        assert_eq!(shown("http://127.0.0.1:5/a/b"), "/a/b");
    }
}
