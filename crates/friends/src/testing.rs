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

/// Runs all of these, four at once, also after one has failed; and says at the end which did.
#[cfg(test)]
pub(crate) fn each<T: Send>(seeds: std::ops::Range<u64>, f: impl Fn(u64) -> T + Sync) -> Vec<T> {
    use std::sync::{Mutex, atomic::AtomicU64, atomic::Ordering::Relaxed};
    let (next, done, bad) = (AtomicU64::new(seeds.start), Mutex::new(vec![]), Mutex::new(vec![]));
    std::thread::scope(|s| {
        for _ in 0..seeds.end.saturating_sub(seeds.start).min(4) {
            s.spawn(|| {
                while let Some(seed) = Some(next.fetch_add(1, Relaxed)).filter(|n| *n < seeds.end) {
                    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(seed))) {
                        Ok(t) => done.lock().unwrap().push(t),
                        Err(_) => {
                            eprintln!("BAD seed {seed}");
                            bad.lock().unwrap().push(seed);
                        }
                    }
                }
            });
        }
    });
    let bad = bad.into_inner().unwrap();
    assert!(bad.is_empty(), "these seeds failed: {bad:?}");
    done.into_inner().unwrap()
}
