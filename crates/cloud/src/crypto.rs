//! Sealing: everything n0te puts into a cloud is sealed with the vault key (XChaCha20-Poly1305,
//! a random nonce per file); file names tell nothing (object ids are keyed hashes).
//!
//! The vault key is 32 random bytes. A new vault keeps it in the clear in vault.json (anyone
//! with access to the cloud account can read the notes, and a new device needs nothing but the
//! sign-in); with protection, which the user switches on, the cloud holds a new key only
//! wrapped by the recovery code, and the provider sees nothing it can read.

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;

use crate::{Error, Result};

const MAGIC: &[u8; 4] = b"n0c1";
const NONCE: usize = 24;

#[derive(Clone, PartialEq, Eq)]
pub struct Key([u8; 32]);

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Key({})", self.id())
    }
}

impl Key {
    pub fn generate() -> Key {
        let mut k = [0u8; 32];
        rand::rng().fill_bytes(&mut k);
        Key(k)
    }

    pub fn from_bytes(b: &[u8]) -> Result<Key> {
        Ok(Key(<[u8; 32]>::try_from(b).map_err(|_| Error::Invalid("Schlüssel hat die falsche Länge".into()))?))
    }

    pub fn bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn to_b64(&self) -> String {
        data_encoding::BASE64URL_NOPAD.encode(&self.0)
    }

    pub fn from_b64(s: &str) -> Result<Key> {
        Key::from_bytes(&data_encoding::BASE64URL_NOPAD.decode(s.trim().as_bytes()).map_err(|_| Error::Invalid("Schlüssel unlesbar".into()))?)
    }

    fn sub(&self, context: &str) -> [u8; 32] {
        blake3::derive_key(context, &self.0)
    }

    /// A short public name of the key: tells whether two devices hold the same key (and a
    /// wrong recovery code from a right one) without revealing it.
    pub fn id(&self) -> String {
        data_encoding::HEXLOWER.encode(&self.sub("n0te cloud key id v1")[..8])
    }

    /// The name an object is stored under: a keyed hash of its contents. Equal contents get
    /// the same name (stored once), and the name tells the provider nothing about them.
    pub fn object_id(&self, plain: &[u8]) -> String {
        let h = blake3::keyed_hash(&self.sub("n0te cloud object id v1"), plain);
        h.to_hex()[..40].to_string()
    }

    /// Seals `plain`: magic, random nonce, ciphertext with its tag.
    pub fn seal(&self, plain: &[u8]) -> Vec<u8> {
        let cipher = XChaCha20Poly1305::new((&self.sub("n0te cloud seal v1")).into());
        let mut nonce = [0u8; NONCE];
        rand::rng().fill_bytes(&mut nonce);
        let ct = cipher.encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad: MAGIC }).expect("encryption cannot fail");
        let mut out = Vec::with_capacity(MAGIC.len() + NONCE + ct.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ct);
        out
    }

    /// Opens what [`Key::seal`] made with this key. Anything else (another key, a file cut
    /// short or changed) is an error, never wrong data.
    pub fn open(&self, sealed: &[u8]) -> Result<Vec<u8>> {
        if sealed.len() < MAGIC.len() + NONCE + 16 || &sealed[..4] != MAGIC {
            return Err(Error::Damaged("keine n0te-Clouddatei".into()));
        }
        let cipher = XChaCha20Poly1305::new((&self.sub("n0te cloud seal v1")).into());
        let nonce = XNonce::from_slice(&sealed[4..4 + NONCE]);
        cipher
            .decrypt(nonce, Payload { msg: &sealed[4 + NONCE..], aad: MAGIC })
            .map_err(|_| Error::Damaged("Datei beschädigt oder mit anderem Schlüssel".into()))
    }
}

/// A recovery code: 20 random bytes as 32 base32 characters in groups of four
/// ("ABCD-EFGH-…"). Typed back in, it unlocks the vault on a new device.
pub fn new_recovery_code() -> String {
    let mut b = [0u8; 20];
    rand::rng().fill_bytes(&mut b);
    format_code(&data_encoding::BASE32_NOPAD.encode(&b))
}

fn format_code(s: &str) -> String {
    s.as_bytes().chunks(4).map(|c| std::str::from_utf8(c).unwrap_or("")).collect::<Vec<_>>().join("-")
}

/// The bytes of a recovery code as typed: case, spaces and dashes don't matter, and the digits
/// people confuse with letters (0, 1, 8) are read as O, I, B.
pub fn parse_recovery_code(code: &str) -> Result<[u8; 20]> {
    let clean: String = code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| match c.to_ascii_uppercase() {
            '0' => 'O',
            '1' => 'I',
            '8' => 'B',
            c => c,
        })
        .collect();
    let b = data_encoding::BASE32_NOPAD.decode(clean.as_bytes()).map_err(|_| Error::Invalid("Wiederherstellungscode unlesbar".into()))?;
    <[u8; 20]>::try_from(b.as_slice()).map_err(|_| Error::Invalid("Wiederherstellungscode hat die falsche Länge".into()))
}

/// The key that wraps the vault key for a recovery code (the code has 160 random bits, so a
/// plain key derivation is as strong as a slow one).
pub fn recovery_key(code: &str) -> Result<Key> {
    Ok(Key(blake3::derive_key("n0te cloud recovery v1", &parse_recovery_code(code)?)))
}

/// A random hex token (OAuth state, PKCE verifier).
pub fn random_token(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut b);
    data_encoding::BASE64URL_NOPAD.encode(&b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_data_opens_only_with_its_key_and_unchanged() {
        let k = Key::generate();
        let sealed = k.seal(b"Analysis, Seite 3");
        assert_ne!(&sealed[28..], b"Analysis, Seite 3");
        assert_eq!(k.open(&sealed).unwrap(), b"Analysis, Seite 3");
        assert_ne!(k.seal(b"x"), k.seal(b"x"), "a fresh nonce each time");
        assert!(Key::generate().open(&sealed).is_err(), "another key");
        let mut bad = sealed.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(k.open(&bad).is_err(), "changed");
        assert!(k.open(&sealed[..sealed.len() - 1]).is_err(), "cut short");
        assert!(k.open(b"").is_err());
        assert_eq!(k.open(&k.seal(b"")).unwrap(), b"");
    }

    #[test]
    fn object_ids_are_stable_per_key_and_reveal_nothing() {
        let (a, b) = (Key::generate(), Key::generate());
        assert_eq!(a.object_id(b"pdf"), a.object_id(b"pdf"));
        assert_ne!(a.object_id(b"pdf"), b.object_id(b"pdf"));
        assert_ne!(a.object_id(b"pdf"), blake3::hash(b"pdf").to_hex()[..40].to_string());
        assert_eq!(a.object_id(b"x").len(), 40);
        assert_eq!(Key::from_b64(&a.to_b64()).unwrap(), a);
        assert_eq!(a.id().len(), 16);
    }

    #[test]
    fn recovery_codes_read_back_forgivingly() {
        let code = new_recovery_code();
        assert_eq!(code.len(), 32 + 7);
        assert_eq!(code.matches('-').count(), 7);
        let k = recovery_key(&code).unwrap();
        let typed = code.to_lowercase().replace('-', " ").replace('O', "0");
        assert_eq!(recovery_key(&typed).unwrap(), k);
        assert_eq!(recovery_key(&code.replace('O', "0").replace('I', "1").replace('B', "8")).unwrap(), k);
        assert!(recovery_key("ABCD").is_err());
        assert!(recovery_key("").is_err());
        assert_ne!(recovery_key(&new_recovery_code()).unwrap(), k);
    }
}
