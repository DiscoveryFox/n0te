//! Files: offered in a message, brought only when tapped, over any way that carries them.
//!
//! A file is sealed with its own key (it is in the offer), in blocks of 64 KiB with the STREAM
//! construction, so the engine can stream it directly or put the sealed file into Drive. The
//! receiver checks every block, the end, the size and the hash of the whole.

use std::io::{Read, Write};

use chacha20poly1305::XChaCha20Poly1305;
use chacha20poly1305::aead::KeyInit;
use chacha20poly1305::aead::stream::{DecryptorBE32, EncryptorBE32};

use crate::content::{FileKind, FileOffer};
use crate::crypto::{Random, Secret, TAG, random};
use crate::{Error, Result};

const BLOCK: usize = 64 << 10;
/// The nonce at the start (STREAM adds the block number and the end mark).
const START: usize = 19;

fn cipher(offer_key: &[u8; 32]) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new((&Secret(*offer_key).derive("n0te friends file v1", &[]).0).into())
}

/// Describes a file for a message.
pub fn offer(name: &str, kind: FileKind, pages: u32, mut data: impl Read, rng: &mut dyn Random) -> Result<FileOffer> {
    let mut h = blake3::Hasher::new();
    let size = std::io::copy(&mut data, &mut h)?;
    Ok(FileOffer { hash: *h.finalize().as_bytes(), key: random(rng), name: safe_name(name), size, kind, pages })
}

/// Reads until `buf` is full or the end.
fn fill(r: &mut impl Read, buf: &mut [u8]) -> Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(n)
}

/// The size of the sealed file.
pub fn sealed_size(size: u64) -> u64 {
    size.saturating_add(START as u64 + (size / BLOCK as u64 + 1) * TAG as u64)
}

/// Seals a file for its way: a random nonce, then the blocks (so sealing it twice, even after the
/// file changed, never repeats a nonce).
pub fn seal(offer: &FileOffer, mut from: impl Read, mut to: impl Write, rng: &mut dyn Random) -> Result<()> {
    let nonce: [u8; START] = random(rng);
    to.write_all(&nonce)?;
    let mut stream = EncryptorBE32::from_aead(cipher(&offer.key), (&nonce).into());
    let mut buf = vec![0u8; BLOCK];
    let mut h = blake3::Hasher::new();
    loop {
        let n = fill(&mut from, &mut buf)?;
        h.update(&buf[..n]);
        if n < BLOCK {
            // Checked before the last block leaves: a file changed since it was offered never
            // arrives as whole.
            if *h.finalize().as_bytes() != offer.hash {
                return Err(Error::Changed);
            }
            to.write_all(&stream.encrypt_last(&buf[..n]).map_err(|_| Error::TooBig)?)?;
            return Ok(());
        }
        to.write_all(&stream.encrypt_next(&buf[..n]).map_err(|_| Error::TooBig)?)?;
    }
}

/// Opens a sealed file. Write to a temporary file and keep it only if this says Ok.
pub fn open(offer: &FileOffer, mut from: impl Read, mut to: impl Write) -> Result<()> {
    let mut nonce = [0u8; START];
    if fill(&mut from, &mut nonce)? < START {
        return Err(Error::Forged);
    }
    let mut stream = DecryptorBE32::from_aead(cipher(&offer.key), (&nonce).into());
    let mut buf = vec![0u8; BLOCK + TAG];
    let mut h = blake3::Hasher::new();
    let mut size = 0u64;
    let mut put = |plain: &[u8], h: &mut blake3::Hasher| -> Result<()> {
        size += plain.len() as u64;
        if size > offer.size {
            return Err(Error::Forged);
        }
        h.update(plain);
        Ok(to.write_all(plain)?)
    };
    loop {
        let n = fill(&mut from, &mut buf)?;
        if n < buf.len() {
            put(&stream.decrypt_last(&buf[..n]).map_err(|_| Error::Forged)?, &mut h)?;
            return if size == offer.size && *h.finalize().as_bytes() == offer.hash { Ok(()) } else { Err(Error::Forged) };
        }
        put(&stream.decrypt_next(&buf[..n]).map_err(|_| Error::Forged)?, &mut h)?;
    }
}

/// A file name from someone else that can't leave the folder it is put into, on any system.
pub fn safe_name(name: &str) -> String {
    let s: String = crate::codec::clean(name, 120).chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\n') { '_' } else { c }).collect();
    let s = s.trim().trim_start_matches('.').trim_end_matches(['.', ' ']).to_string();
    let stem = s.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit()));
    match (s.is_empty(), device) {
        (true, _) => "Datei".into(),
        (_, true) => format!("_{s}"),
        _ => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::SeededRandom;

    #[test]
    fn files_of_every_size_arrive_whole_or_not_at_all() {
        let mut rng = SeededRandom::new(4);
        for n in [0, 1, BLOCK - 1, BLOCK, BLOCK + 1, 3 * BLOCK + 7] {
            let data: Vec<u8> = (0..n).map(|i| (i % 251) as u8).collect();
            let o = offer("a.pdf", FileKind::Pdf, 1, &data[..], &mut rng).unwrap();
            let mut sealed = Vec::new();
            seal(&o, &data[..], &mut sealed, &mut rng).unwrap();
            assert_eq!(sealed.len() as u64, sealed_size(n as u64));
            let mut back = Vec::new();
            open(&o, &sealed[..], &mut back).unwrap();
            assert_eq!(back, data);
            assert!(open(&o, &sealed[..sealed.len() - 1], Vec::new()).is_err());
            if n > 2 * BLOCK {
                assert!(open(&o, &sealed[..START + BLOCK + TAG], Vec::new()).is_err(), "cut at a block");
                let (start, blocks) = sealed.split_at(START);
                let one = BLOCK + TAG;
                let swapped = [start, &blocks[one..2 * one], &blocks[..one], &blocks[2 * one..]].concat();
                assert!(open(&o, &swapped[..], Vec::new()).is_err());
            }
            let mut other = data.clone();
            other.push(1);
            assert!(matches!(seal(&o, &other[..], Vec::new(), &mut rng), Err(Error::Changed)));
        }
    }

    #[test]
    fn names_stay_in_their_folder() {
        for (bad, good) in [("../../etc/passwd", "_.._etc_passwd"), ("", "Datei"), ("..", "Datei"), ("a\u{202E}fdp.exe", "afdp.exe"), ("con.txt", "_con.txt"), ("C:\\x", "C__x"), ("Übung 3.pdf", "Übung 3.pdf")] {
            assert_eq!(safe_name(bad), good);
        }
    }
}
