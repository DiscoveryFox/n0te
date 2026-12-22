//! The four words both sides compare: 4 × 11 bits, from a list of 2048 German nouns.
//!
//! The list (`words.txt`) was put together for n0te: everyday nouns, no umlauts, no two of them
//! one letter apart, nothing offensive.

/// The list, sorted.
pub fn list() -> &'static [&'static str] {
    static LIST: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| include_str!("words.txt").lines().filter(|l| !l.is_empty()).collect())
}

/// The words for the first 44 bits of `h`.
pub(crate) fn words(h: &[u8; 32]) -> [String; 4] {
    let bits = u64::from_be_bytes(h[..8].try_into().expect("8 bytes"));
    std::array::from_fn(|i| list()[((bits >> (53 - 11 * i)) & 0x7FF) as usize].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_whole_and_no_two_words_are_easily_mixed_up() {
        let l = list();
        assert_eq!(l.len(), 2048);
        assert!(l.is_sorted() && l.iter().all(|w| (3..=11).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase())));
        for (i, a) in l.iter().enumerate() {
            for b in &l[i + 1..] {
                assert_ne!(a, b);
                let near = a.len() == b.len() && a.bytes().zip(b.bytes()).filter(|(x, y)| x != y).count() < 2;
                assert!(!near, "{a} / {b}");
            }
        }
    }

    #[test]
    fn eleven_bits_choose_each_word() {
        let mut h = [0u8; 32];
        assert_eq!(words(&h), [list()[0]; 4].map(String::from));
        h[..8].copy_from_slice(&[0xFF; 8]);
        assert_eq!(words(&h), [list()[2047]; 4].map(String::from));
        h[..8].copy_from_slice(&(1u64 << 53 | 2 << 42 | 3 << 31 | 4 << 20).to_be_bytes());
        assert_eq!(words(&h), [list()[1], list()[2], list()[3], list()[4]].map(String::from));
    }
}
