//! For tests: random bytes that are the same in every run. Never for real keys.

use crate::crypto::Random;

pub struct SeededRandom(blake3::OutputReader);

impl SeededRandom {
    pub fn new(seed: u64) -> SeededRandom {
        SeededRandom(blake3::Hasher::new().update(&seed.to_le_bytes()).finalize_xof())
    }
    /// A number below `n`.
    pub fn below(&mut self, n: u64) -> u64 {
        let mut b = [0u8; 8];
        self.fill(&mut b);
        u64::from_le_bytes(b) % n.max(1)
    }
}

impl Random for SeededRandom {
    fn fill(&mut self, buf: &mut [u8]) {
        self.0.fill(buf);
    }
}
