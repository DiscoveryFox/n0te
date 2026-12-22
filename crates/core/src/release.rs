//! Versions of n0te's releases, as the updaters compare them (desktop here, Android the same in
//! Updater.kt): a tag "v1.0.0-alpha.1" is version "1.0.0-alpha.1"; versions are ordered as in
//! semver, a release above its pre-releases: 0.53.0 < 1.0.0-alpha.1 < 1.0.0-alpha.2 <
//! 1.0.0-beta.1 < 1.0.0-rc.1 < 1.0.0. Pre-releases are only offered when "Vorabversionen
//! anbieten" is on.

use std::cmp::Ordering;

/// The version in a tag or name: "v1.0.0-alpha.1" → "1.0.0-alpha.1", "n0te-v0.27" → "0.27";
/// build metadata ("+abc") goes. None without one.
pub fn version_of(tag: &str) -> Option<String> {
    let b = tag.as_bytes();
    // A version starts with a digit at the start, after "v" or after something not a letter or
    // digit (the 0 of "n0te" doesn't).
    for start in (0..b.len()).filter(|&i| b[i].is_ascii_digit() && (i == 0 || b[i - 1] == b'v' || !b[i - 1].is_ascii_alphanumeric())) {
        let rest = &tag[start..];
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '-')).unwrap_or(rest.len());
        let v = rest[..end].trim_end_matches(['.', '-']);
        let (core, _) = split(v);
        if core.split('.').all(|p| !p.is_empty() && p.parse::<u64>().is_ok()) {
            return Some(v.to_string());
        }
    }
    None
}

/// "1.0.0-alpha.1" → ("1.0.0", "alpha.1").
fn split(v: &str) -> (&str, &str) {
    let v = v.split('+').next().unwrap_or(v);
    v.split_once('-').unwrap_or((v, ""))
}

/// Whether `v` is a pre-release ("1.0.0-alpha.1").
pub fn is_pre(v: &str) -> bool {
    version_of(v).is_some_and(|v| !split(&v).1.is_empty())
}

/// How `a` and `b` order (tags work too); None when one has no version.
pub fn compare(a: &str, b: &str) -> Option<Ordering> {
    let (a, b) = (version_of(a)?, version_of(b)?);
    let ((ca, la), (cb, lb)) = (split(&a), split(&b));
    let num = |s: &str| s.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (x, y) = (num(ca), num(cb));
    for i in 0..x.len().max(y.len()) {
        match x.get(i).unwrap_or(&0).cmp(y.get(i).unwrap_or(&0)) {
            Ordering::Equal => {}
            o => return Some(o),
        }
    }
    Some(labels(la, lb))
}

/// Semver's order of pre-release labels: none is highest; part by part, numbers by value and
/// below words; more parts above fewer.
fn labels(a: &str, b: &str) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    let (p, q): (Vec<&str>, Vec<&str>) = (a.split('.').collect(), b.split('.').collect());
    for (x, y) in p.iter().zip(&q) {
        let o = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(m), Ok(n)) => m.cmp(&n),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            _ => x.cmp(y),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    p.len().cmp(&q.len())
}

/// Whether `a` is newer than `b`.
pub fn newer(a: &str, b: &str) -> bool {
    compare(a, b) == Some(Ordering::Greater)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_from_tags() {
        assert_eq!(version_of("v1.0.0-alpha.1").as_deref(), Some("1.0.0-alpha.1"));
        assert_eq!(version_of("n0te-v0.27").as_deref(), Some("0.27"), "the 0 of n0te is no version");
        assert_eq!(version_of("0.53.0").as_deref(), Some("0.53.0"));
        assert_eq!(version_of("v1.0.0-beta.2+build.5").as_deref(), Some("1.0.0-beta.2"));        assert_eq!(version_of("nightly"), None);
        assert!(is_pre("v1.0.0-alpha.1") && !is_pre("v1.0.0") && !is_pre("x"));
    }

    #[test]
    fn the_alphas_come_before_the_release_and_after_the_last_one() {
        let order = ["0.53.0", "1.0.0-alpha.1", "1.0.0-alpha.2", "1.0.0-alpha.10", "1.0.0-beta.1", "1.0.0-rc.1", "1.0.0", "1.0.1-alpha.1", "1.0.1"];
        for (i, a) in order.iter().enumerate() {
            for (j, b) in order.iter().enumerate() {
                assert_eq!(newer(a, b), i > j, "{a} vs {b}");
            }
        }
        assert!(newer("v1.0.0-alpha.1", "0.53.0"), "tags too");
        assert!(!newer("1.0.0", "v1.0.0"), "the same");
        assert!(newer("1.0", "0.99.99") && !newer("0.26", "0.26.0"));
        assert!(newer("1.0.0-alpha.beta", "1.0.0-alpha.1"), "words above numbers");
        assert!(newer("1.0.0-alpha.1.1", "1.0.0-alpha.1"), "more parts above fewer");
        assert!(!newer("x", "1.0.0") && !newer("1.0.0", "x") && compare("1.0", "y").is_none());
    }
}
