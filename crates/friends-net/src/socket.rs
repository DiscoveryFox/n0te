//! One connection to a relay: names looked up, only public addresses, TLS as everywhere in n0te,
//! WebSocket on top. What comes from the other end is limited before it is kept.

use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use rustls::pki_types::ServerName;
use rustls::{CertificateError, ClientConfig};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_websockets::{ClientBuilder, Error, Limits, WebSocketStream, upgrade};

use crate::Pace;
use crate::address::{Relay, public};
use crate::nostr::http_date;

/// The longest message taken. (Anyone may put events into a mailbox whose address they saw; the
/// relays' own limits are below this, so such a thing is skipped and doesn't end the connection.)
const MAX_MESSAGE: usize = 1 << 20;
/// What the answer to the first request may be long.
const MAX_HEAD: usize = 16 << 10;

/// Why a relay can't be used right now.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Trouble {
    /// It has too much to do, or we ask too much: leave it alone for longer.
    Slow,
    Down(String),
    /// Its certificate isn't valid at this time: most likely this device's clock is wrong.
    Clock,
}

impl Trouble {
    pub(crate) fn text(&self) -> String {
        match self {
            Trouble::Slow => "überlastet".into(),
            Trouble::Down(s) => s.clone(),
            Trouble::Clock => "Uhrzeit passt nicht".into(),
        }
    }
}

pub(crate) fn down(e: impl std::fmt::Display) -> Trouble {
    Trouble::Down(e.to_string().chars().take(200).collect())
}

pub(crate) trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

/// Counts what is read until `left` is used up.
pub(crate) struct Io {
    inner: Box<dyn Stream>,
    left: usize,
}

impl AsyncRead for Io {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        if self.left == 0 {
            return Poll::Ready(Err(io::Error::other("zu lange Antwort")));
        }
        let before = buf.filled().len();
        ready!(Pin::new(&mut *self.inner).poll_read(cx, buf))?;
        let n = buf.filled().len() - before;
        self.left = self.left.saturating_sub(n);
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Io {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut *self.inner).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut *self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut *self.inner).poll_shutdown(cx)
    }
}

pub(crate) type Socket = WebSocketStream<Io>;

/// Connects. `own`: the user wrote this relay down, so it may be in their own network.
/// Also says what time it is there (seconds), if the relay tells.
pub(crate) async fn connect(r: &Relay, tls: &Arc<ClientConfig>, own: bool, pace: &Pace) -> Result<(Socket, Option<u64>), Trouble> {
    timeout(pace.connect, open(r, tls, own, pace.connect / 3)).await.unwrap_or_else(|_| Err(Trouble::Down("keine Antwort".into())))
}

async fn open(r: &Relay, tls: &Arc<ClientConfig>, own: bool, each: Duration) -> Result<(Socket, Option<u64>), Trouble> {
    let found = tokio::net::lookup_host((r.host.as_str(), r.port)).await.map_err(down)?;
    let (v6, v4): (Vec<SocketAddr>, Vec<SocketAddr>) = found.take(16).filter(|a| own || !r.tls || public(a.ip())).partition(SocketAddr::is_ipv6);
    // One of each kind in turn: a network may have only one of them.
    let mut order: Vec<&SocketAddr> = Vec::new();
    for i in 0..v4.len().max(v6.len()) {
        order.extend(v4.get(i));
        order.extend(v6.get(i));
    }
    let mut tcp = Err(Trouble::Down("keine Adresse im Internet".into()));
    for a in order.into_iter().take(4) {
        tcp = match timeout(each, TcpStream::connect(a)).await {
            Ok(Ok(s)) => Ok(s),
            Ok(Err(e)) => Err(down(e)),
            Err(_) => Err(Trouble::Down("keine Antwort".into())),
        };
        if tcp.is_ok() {
            break;
        }
    }
    talk(r, tls, tcp?).await
}

async fn talk(r: &Relay, tls: &Arc<ClientConfig>, tcp: TcpStream) -> Result<(Socket, Option<u64>), Trouble> {
    let _ = tcp.set_nodelay(true);
    let inner: Box<dyn Stream> = if r.tls {
        let name = ServerName::try_from(r.host.clone()).map_err(down)?;
        Box::new(tokio_rustls::TlsConnector::from(tls.clone()).connect(name, tcp).await.map_err(why)?)
    } else {
        Box::new(tcp)
    };
    // Named, but not more: relays may want to know which program it is, not which version or system.
    let agent = ("user-agent".parse().map_err(down)?, "n0te".parse().map_err(down)?);
    let ws = ClientBuilder::new().uri(&r.url()).map_err(down)?.limits(Limits::default().max_payload_len(Some(MAX_MESSAGE))).add_header(agent.0, agent.1).map_err(down)?;
    match ws.connect_on(Io { inner, left: MAX_HEAD }).await {
        Ok((mut s, head)) => {
            s.get_mut().left = usize::MAX;
            Ok((s, head.headers().get("date").and_then(|d| d.to_str().ok()).and_then(http_date)))
        }
        Err(Error::Upgrade(upgrade::Error::DidNotSwitchProtocols(429 | 503))) => Err(Trouble::Slow),
        Err(e) => Err(down(e)),
    }
}

fn why(e: io::Error) -> Trouble {
    match e.get_ref().and_then(|e| e.downcast_ref::<rustls::Error>()) {
        Some(rustls::Error::InvalidCertificate(CertificateError::Expired | CertificateError::ExpiredContext { .. } | CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. })) => Trouble::Clock,
        _ => down(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use data_encoding::BASE64;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
    use tokio_websockets::ServerBuilder;

    // Certificates for "relay.test", made for this test: valid until 2120, and one that ended
    // in 2021. The key is worth nothing.
    const GOOD: &str = "MIIBcjCCARigAwIBAgIULOWRUNRDCk86JvE08vHj8DQ7w3swCgYIKoZIzj0EAwIwFDESMBAGA1UEAwwJbjB0ZSB0ZXN0MCAXDTIwMDEwMTAwMDAwMFoYDzIxMjAwMTAxMDAwMDAwWjAUMRIwEAYDVQQDDAluMHRlIHRlc3QwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNCAATRR4CqX4LcD6B5Uz7anN1fsDC6tXUdDhzfHkhae/rXMg6g23CVGnyzt54Hf7fRfw8J1KMFCqPyzIgSGNPl59Uio0YwRDAdBgNVHQ4EFgQU6E2Zk6hBgRjT65/vs0pGJpLupWkwFQYDVR0RBA4wDIIKcmVsYXkudGVzdDAMBgNVHRMBAf8EAjAAMAoGCCqGSM49BAMCA0gAMEUCIQCidGtGIc3LQC6Ph/GniNRz9A1l0U5+ru/okJFfwejq7QIgAQVtxB+KT5pIp21GUKRUFYSpK7IiQjHEg1h7hUaSHVQ=";
    const OLD: &str = "MIIBbjCCARagAwIBAgIUJegxwyB6hb3ZTnibxwEEKHvQWZUwCgYIKoZIzj0EAwIwFDESMBAGA1UEAwwJbjB0ZSB0ZXN0MB4XDTIwMDEwMTAwMDAwMFoXDTIxMDEwMTAwMDAwMFowFDESMBAGA1UEAwwJbjB0ZSB0ZXN0MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE0UeAql+C3A+geVM+2pzdX7AwurV1HQ4c3x5IWnv61zIOoNtwlRp8s7eeB3+30X8PCdSjBQqj8syIEhjT5efVIqNGMEQwHQYDVR0OBBYEFOhNmZOoQYEY0+uf77NKRiaS7qVpMBUGA1UdEQQOMAyCCnJlbGF5LnRlc3QwDAYDVR0TAQH/BAIwADAKBggqhkjOPQQDAgNGADBDAh9mjqjT/FZyNXIlSBCEIKt166LMSYcJbKd6SKamK5qrAiBGLhAx/MN3kVXLv6zCKGigR9L8ZgpkZjKGb59IiKDr5g==";
    const KEY: &str = "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg/J9IabqAC2v1QowfA4SkPynF7gG5sxMCchAvZ8jb/GShRANCAATRR4CqX4LcD6B5Uz7anN1fsDC6tXUdDhzfHkhae/rXMg6g23CVGnyzt54Hf7fRfw8J1KMFCqPyzIgSGNPl59Ui";

    fn der(s: &str) -> Vec<u8> {
        BASE64.decode(s.as_bytes()).unwrap()
    }

    /// Connects to a relay on this machine that shows this certificate, by this name.
    async fn try_with(cert: &str, name: &str, trusted: bool) -> Result<Option<u64>, Trouble> {
        let ring = || Arc::new(rustls::crypto::ring::default_provider());
        let cert = CertificateDer::from(der(cert));
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(der(KEY)));
        let server = rustls::ServerConfig::builder_with_provider(ring()).with_safe_default_protocol_versions().unwrap().with_no_client_auth().with_single_cert(vec![cert.clone()], key).unwrap();
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = l.local_addr().unwrap();
        tokio::spawn(async move {
            let (tcp, _) = l.accept().await.unwrap();
            let Ok(tls) = tokio_rustls::TlsAcceptor::from(Arc::new(server)).accept(tcp).await else { return };
            let head = ("date".parse().unwrap(), "Sun, 06 Nov 1994 08:49:37 GMT".parse().unwrap());
            let (_, mut ws) = ServerBuilder::new().add_header(head.0, head.1).unwrap().accept(tls).await.unwrap();
            let _ = futures_util::StreamExt::next(&mut ws).await;
        });
        let client = if trusted {
            let mut roots = rustls::RootCertStore::empty();
            roots.add(cert).unwrap();
            ClientConfig::builder_with_provider(ring()).with_safe_default_protocol_versions().unwrap().with_root_certificates(roots).with_no_client_auth()
        } else {
            n0te_cloud::backend::http::tls()
        };
        let relay = Relay::parse(name).unwrap();
        talk(&relay, &Arc::new(client), TcpStream::connect(at).await.unwrap()).await.map(|(_, date)| date)
    }

    #[tokio::test]
    async fn only_encrypted_and_only_with_the_right_name() {
        assert_eq!(try_with(GOOD, "relay.test", true).await, Ok(Some(784_111_777)));
        assert!(matches!(try_with(GOOD, "other.test", true).await, Err(Trouble::Down(_))), "someone else's certificate");
        assert!(matches!(try_with(GOOD, "relay.test", false).await, Err(Trouble::Down(_))), "nobody vouches for it");
        assert_eq!(try_with(OLD, "relay.test", true).await, Err(Trouble::Clock));
    }

    #[tokio::test]
    async fn a_friends_relay_cannot_lead_into_the_own_network() {
        let tls = Arc::new(n0te_cloud::backend::http::tls());
        // A name that leads to this machine (the resolver answers without asking anybody).
        let r = Relay { host: "localhost".into(), ..Relay::parse("relay.test").unwrap() };
        let e = open(&r, &tls, false, Duration::from_secs(1)).await.err();
        assert_eq!(e, Some(Trouble::Down("keine Adresse im Internet".into())));
    }
}
