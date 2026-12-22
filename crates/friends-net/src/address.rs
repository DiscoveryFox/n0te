//! Names of relays. They come from the settings and from friends, so they are read strictly:
//! only encrypted connections, only names (no numbers), and only to the public internet, so that
//! a friend can't make this device knock at things in its own network.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// A relay's address. Shown and stored as its name: "nos.lol", "relay.example:444/path".
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Relay {
    pub(crate) name: String,
    pub(crate) host: String,
    pub(crate) port: u16,
    /// Off only in tests, for a relay on this machine.
    pub(crate) tls: bool,
}

/// What a person who reads no relays says instead of a list.
pub const NONE: &str = "-";

impl Relay {
    /// Reads "nos.lol", "wss://nos.lol/". None for anything else than a name on the internet.
    pub fn parse(text: &str) -> Option<Relay> {
        let text = text.trim();
        if text.len() > 256 {
            return None;
        }
        let rest = match text.split_once("://") {
            Some((s, rest)) if s.eq_ignore_ascii_case("wss") => rest,
            Some(_) => return None,
            None => text,
        };
        let (at, path) = rest.split_once('/').unwrap_or((rest, ""));
        let path = path.trim_end_matches('/');
        let (host, port) = match at.split_once(':') {
            Some((h, p)) => (h, p.parse::<u16>().ok().filter(|p| *p > 0 && p.to_string().len() == at.len() - h.len() - 1)?),
            None => (at, 443),
        };
        let host = host.to_ascii_lowercase();
        let label = |l: &str| !l.is_empty() && l.len() <= 63 && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') && !l.starts_with('-') && !l.ends_with('-');
        let last = host.rsplit('.').next()?;
        if host.len() > 253 || !host.contains('.') || !host.split('.').all(label) || !last.bytes().any(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        if !path.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~/".contains(&b)) {
            return None;
        }
        Some(Relay { name: Self::named(&host, port, path), host, port, tls: true })
    }

    fn named(host: &str, port: u16, path: &str) -> String {
        let mut n = host.to_string();
        if port != 443 {
            n.push_str(&format!(":{port}"));
        }
        if !path.is_empty() {
            n.push_str(&format!("/{path}"));
        }
        n
    }

    /// A relay on this machine without TLS ("ws://127.0.0.1:1234"), for tests.
    #[doc(hidden)]
    pub fn local(port: u16) -> Relay {
        Relay { name: format!("127.0.0.1:{port}"), host: "127.0.0.1".into(), port, tls: false }
    }

    /// [`Relay::parse`], and local ones too if `local` (tests).
    pub(crate) fn read(text: &str, local: bool) -> Option<Relay> {
        match text.strip_prefix("127.0.0.1:") {
            Some(p) if local => p.parse().ok().map(Relay::local),
            _ => Relay::parse(text),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn url(&self) -> String {
        format!("{}://{}", if self.tls { "wss" } else { "ws" }, self.name)
    }
}

impl fmt::Display for Relay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

/// Whether an address is on the public internet.
pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => public4(a),
        IpAddr::V6(a) => public6(a),
    }
}

fn public4(a: Ipv4Addr) -> bool {
    let o = a.octets();
    !(o[0] == 0
        || o[0] >= 224 // multicast, reserved, broadcast
        || a.is_private()
        || a.is_loopback()
        || a.is_link_local()
        || a.is_documentation()
        || (o[0] == 100 && o[1] & 0xC0 == 64) // carrier's NAT, Tailscale
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
        || (o[0] == 198 && o[1] & 0xFE == 18))
}

fn public6(a: Ipv6Addr) -> bool {
    if let Some(v4) = a.to_ipv4_mapped() {
        return public4(v4);
    }
    let s = a.segments();
    // Networks with IPv6 only reach the old internet through these (NAT64).
    if s[..6] == [0x64, 0xFF9B, 0, 0, 0, 0] {
        return public4(Ipv4Addr::from(((s[6] as u32) << 16) | s[7] as u32));
    }
    // Everything handed out so far lies in 2000::/3.
    s[0] & 0xE000 == 0x2000 && !(s[0] == 0x2001 && s[1] == 0x0DB8) && s[0] != 0x2002 && !(s[0] == 0x2001 && s[1] == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_read_strictly() {
        for (text, name) in [
            ("nos.lol", "nos.lol"),
            (" wss://Nos.LOL/ ", "nos.lol"),
            ("WSS://relay.example:444/a/b/", "relay.example:444/a/b"),
            ("relay.example:443", "relay.example"),
            ("xn--bcher-kva.example", "xn--bcher-kva.example"),
        ] {
            let r = Relay::parse(text).unwrap();
            assert_eq!(r.name(), name);
            assert_eq!(Relay::parse(r.name()).unwrap(), r, "its name reads back");
        }
        assert_eq!(Relay::parse("relay.example:444/a").unwrap().url(), "wss://relay.example:444/a");
        for bad in [
            "", "-", "localhost", "ws://nos.lol", "http://nos.lol", "127.0.0.1", "127.0.0.1:80", "192.168.1.1", "[::1]", "wss://user@nos.lol", "nos.lol:0", "nos.lol:99999", "nos.lol:+44", "nos.lol?x=1", "nos.lol/#a", "nos..lol", "-a.de", "a.de-", "a b.de", "bücher.example", "0x7f.1", "wss://wss://nos.lol", "nos.lol/%2e%2e",
        ] {
            assert!(Relay::parse(bad).is_none(), "{bad}");
        }
        assert!(Relay::parse(&format!("{}.de", "a".repeat(300))).is_none());
        assert!(Relay::read("127.0.0.1:80", false).is_none());
        assert_eq!(Relay::read("127.0.0.1:80", true), Some(Relay::local(80)));
    }

    #[test]
    fn only_the_public_internet() {
        for good in ["1.1.1.1", "116.203.0.1", "100.128.0.1", "2a01:4f8::1", "::ffff:1.1.1.1", "64:ff9b::101:101"] {
            assert!(public(good.parse().unwrap()), "{good}");
        }
        for bad in [
            "0.0.0.0", "10.1.2.3", "127.0.0.1", "169.254.169.254", "172.16.0.1", "192.168.178.1", "100.64.0.1", "100.115.92.2", "192.0.0.8", "192.0.2.1", "198.18.0.1", "224.0.0.1", "255.255.255.255", "::", "::1", "fe80::1", "fc00::1", "fd7a:115c:a1e0::1", "ff02::1", "::ffff:192.168.0.1",
            "64:ff9b::7f00:1", "2001:db8::1", "2002:7f00:1::",
        ] {
            assert!(!public(bad.parse().unwrap()), "{bad}");
        }
    }
}
