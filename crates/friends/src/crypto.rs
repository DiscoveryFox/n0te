//! The few cryptographic operations the crate uses, all from vetted crates, each in one place.
//!
//! | need | construction | why |
//! |---|---|---|
//! | signatures | Ed25519 (`ed25519-dalek`, `verify_strict`) | iroh's own identity scheme; strict checks refuse weak keys and malleable signatures |
//! | key agreement | X25519 (`curve25519-dalek`, RFC 7748 clamping) | the curve crate is already in the build; an all-zero result is refused |
//! | key derivation | BLAKE3 `derive_key` with one context string per use | what the cloud vault uses; hard domain separation |
//! | encryption | XChaCha20-Poly1305 (`chacha20poly1305`) | what the cloud vault uses; random 24-byte nonces are safe |
//! | files | STREAM (`aead::stream`, Hoang et al. 2015) | detects reordered, missing and cut-off blocks |
//!
//! Sealing to a device follows HPKE's shape (RFC 9180, base and PSK mode): an ephemeral X25519
//! key per parcel, the shared secret, both public keys and the relationship's secret go through
//! the key derivation. It is not HPKE on the wire (no HPKE crate is in the workspace).

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use curve25519_dalek::montgomery::MontgomeryPoint;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use crate::{Error, Result};

/// Where random bytes come from. The app uses [`OsRandom`]; tests use a seeded one.
pub trait Random: Send {
    fn fill(&mut self, buf: &mut [u8]);
}

/// The operating system's generator (through `rand`, as everywhere in n0te).
pub struct OsRandom;

impl Random for OsRandom {
    fn fill(&mut self, buf: &mut [u8]) {
        rand::rng().fill_bytes(buf);
    }
}

pub(crate) fn random<const N: usize>(rng: &mut dyn Random) -> [u8; N] {
    let mut b = [0u8; N];
    rng.fill(&mut b);
    b
}

/// 32 secret bytes: never printed, wiped when dropped.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Secret(pub(crate) [u8; 32]);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(…)")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl Secret {
    pub(crate) fn new(rng: &mut dyn Random) -> Secret {
        Secret(random(rng))
    }

    /// A key for one purpose; `parts` are length-prefixed, so no two lists read the same.
    pub(crate) fn derive(&self, context: &'static str, parts: &[&[u8]]) -> Secret {
        let mut h = blake3::Hasher::new_derive_key(context);
        h.update(&self.0);
        feed(&mut h, parts);
        Secret(*h.finalize().as_bytes())
    }
}

/// A public hash of `parts` for one purpose.
pub(crate) fn hash(context: &'static str, parts: &[&[u8]]) -> [u8; 32] {
    let mut h = blake3::Hasher::new_derive_key(context);
    feed(&mut h, parts);
    *h.finalize().as_bytes()
}

fn feed(h: &mut blake3::Hasher, parts: &[&[u8]]) {
    for p in parts {
        h.update(&(p.len() as u64).to_le_bytes());
        h.update(p);
    }
}

// --- signatures ---------------------------------------------------------------------------------

fn message(context: &str, bytes: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(context.len() + 1 + bytes.len());
    m.extend_from_slice(context.as_bytes());
    m.push(0);
    m.extend_from_slice(bytes);
    m
}

pub(crate) fn sign_public(secret: &Secret) -> [u8; 32] {
    SigningKey::from_bytes(&secret.0).verifying_key().to_bytes()
}

/// Signs `bytes` for one purpose (a signature made for a card never counts for a message).
pub(crate) fn sign(secret: &Secret, context: &str, bytes: &[u8]) -> Vec<u8> {
    SigningKey::from_bytes(&secret.0).sign(&message(context, bytes)).to_bytes().to_vec()
}

pub(crate) fn verify(public: &[u8; 32], context: &str, bytes: &[u8], sig: &[u8]) -> Result<()> {
    let sig: &[u8; 64] = sig.try_into().map_err(|_| Error::Forged)?;
    let key = VerifyingKey::from_bytes(public).map_err(|_| Error::Forged)?;
    key.verify_strict(&message(context, bytes), &Signature::from_bytes(sig)).map_err(|_| Error::Forged)
}

// --- key agreement ------------------------------------------------------------------------------

pub(crate) fn seal_public(secret: &Secret) -> [u8; 32] {
    *MontgomeryPoint::mul_base_clamped(secret.0).as_bytes()
}

/// X25519. An all-zero result (a peer's key of small order) is refused (RFC 7748, section 6.1).
pub(crate) fn agree(secret: &Secret, public: &[u8; 32]) -> Result<Secret> {
    let shared = Secret(*MontgomeryPoint(*public).mul_clamped(secret.0).as_bytes());
    if shared.0.iter().fold(0, |a, b| a | b) == 0 { Err(Error::Forged) } else { Ok(shared) }
}

// --- encryption ---------------------------------------------------------------------------------

/// What sealing adds.
pub(crate) const TAG: usize = 16;
pub(crate) const NONCE: usize = 24;

pub(crate) fn lock(key: &Secret, nonce: &[u8; NONCE], aad: &[u8], plain: &[u8]) -> Vec<u8> {
    XChaCha20Poly1305::new((&key.0).into()).encrypt(XNonce::from_slice(nonce), Payload { msg: plain, aad }).expect("fits in memory")
}

pub(crate) fn unlock(key: &Secret, nonce: &[u8; NONCE], aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
    XChaCha20Poly1305::new((&key.0).into()).decrypt(XNonce::from_slice(nonce), Payload { msg: sealed, aad }).map_err(|_| Error::Forged)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> [u8; 32] {
        data_encoding::HEXLOWER.decode(s.as_bytes()).unwrap().try_into().unwrap()
    }

    /// RFC 7748, section 6.1: the published Diffie-Hellman example.
    #[test]
    fn x25519_matches_the_rfc() {
        let alice = Secret(hex("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a"));
        let bob = Secret(hex("5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb"));
        assert_eq!(seal_public(&bob), hex("de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f"));
        assert_eq!(seal_public(&alice), hex("8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a"));
        assert_eq!(agree(&alice, &seal_public(&bob)).unwrap().0, hex("4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742"));
        assert_eq!(agree(&alice, &seal_public(&bob)).unwrap(), agree(&bob, &seal_public(&alice)).unwrap());
        assert!(agree(&bob, &[0; 32]).is_err(), "a key of small order");
    }

    #[test]
    fn signatures_count_for_one_purpose_only() {
        let k = Secret([7; 32]);
        let sig = sign(&k, "a", b"text");
        assert!(verify(&sign_public(&k), "a", b"text", &sig).is_ok());
        assert!(verify(&sign_public(&k), "b", b"text", &sig).is_err());
        assert!(verify(&sign_public(&k), "a", b"Text", &sig).is_err());
        assert!(verify(&sign_public(&k), "a", b"text", &sig[..63]).is_err());
        assert!(verify(&[0; 32], "a", b"text", &sig).is_err());
    }

    #[test]
    fn parts_of_a_hash_do_not_run_together() {
        assert_ne!(hash("t", &[b"ab", b"c"]), hash("t", &[b"a", b"bc"]));
        assert_eq!(format!("{:?}", Secret([1; 32])), "Secret(…)");
    }
}
