//! The decoder's tokens back to text: a byte-level BPE vocabulary (GPT-2's), where every byte
//! is written as a printable character.

use std::collections::HashMap;

/// Token id → its text (special tokens empty).
pub struct Vocab {
    tokens: Vec<String>,
    bytes: HashMap<char, u8>,
}

/// Ids of the special tokens (the model's generation_config.json).
pub const START: i64 = 1;
pub const END: i64 = 2;

impl Vocab {
    /// From the model's tokenizer.json.
    pub fn parse(json: &str) -> Result<Vocab, String> {
        let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let map = v["model"]["vocab"].as_object().ok_or("tokenizer.json: no vocab")?;
        let n = map.values().filter_map(|i| i.as_u64()).max().unwrap_or(0) as usize + 1;
        let mut tokens = vec![String::new(); n];
        for (text, id) in map {
            if let Some(i) = id.as_u64() {
                tokens[i as usize] = text.clone();
            }
        }
        if let Some(added) = v["added_tokens"].as_array() {
            for t in added {
                if t["special"].as_bool() == Some(true) && let Some(i) = t["id"].as_u64() && (i as usize) < tokens.len() {
                    tokens[i as usize] = String::new();
                }
            }
        }
        Ok(Vocab { tokens, bytes: byte_decoder() })
    }

    pub fn len(&self) -> usize {
        self.tokens.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }

    /// The text of `ids` (unknown ids skipped; bytes that aren't UTF-8 replaced).
    pub fn decode(&self, ids: &[i64]) -> String {
        let mut bytes = Vec::new();
        for &id in ids {
            let Some(t) = usize::try_from(id).ok().and_then(|i| self.tokens.get(i)) else { continue };
            for c in t.chars() {
                match self.bytes.get(&c) {
                    Some(b) => bytes.push(*b),
                    None => bytes.extend(c.to_string().as_bytes()),
                }
            }
        }
        tidy(&String::from_utf8_lossy(&bytes))
    }
}

/// The model writes a space between all tokens (`x ^ { 2 }`): only those LaTeX needs stay,
/// between two letters (`\alpha x`, `\sin x`).
pub fn tidy(s: &str) -> String {
    let chars: Vec<char> = s.trim().chars().collect();
    let mut out = String::with_capacity(chars.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == ' ' {
            let before = out.chars().last();
            let after = chars[i + 1..].iter().copied().find(|c| *c != ' ');
            if before.is_some_and(char::is_alphabetic) && after.is_some_and(char::is_alphabetic) && !out.ends_with(' ') {
                out.push(' ');
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// GPT-2's map of printable characters back to bytes.
fn byte_decoder() -> HashMap<char, u8> {
    let mut printable: Vec<u32> = (b'!' as u32..=b'~' as u32).chain(0xA1..=0xAC).chain(0xAE..=0xFF).collect();
    let mut chars: Vec<u32> = printable.clone();
    let mut extra = 0u32;
    for b in 0..256u32 {
        if !printable.contains(&b) {
            printable.push(b);
            chars.push(256 + extra);
            extra += 1;
        }
    }
    printable.into_iter().zip(chars).filter_map(|(b, c)| char::from_u32(c).map(|c| (c, b as u8))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_level_tokens_become_text_again() {
        let json = r#"{"model":{"vocab":{"<pad>":0,"<s>":1,"</s>":2,"\\":3,"frac":4,"Ġ{":5,"x":6,"}":7,"Ġ+":8,"Ġ1":9}},"added_tokens":[{"id":0,"special":true},{"id":1,"special":true},{"id":2,"special":true}]}"#;
        let v = Vocab::parse(json).unwrap();
        assert_eq!(v.decode(&[1, 3, 4, 5, 6, 7, 8, 9, 2]), r"\frac{x}+1");
    }

    #[test]
    fn spaces_stay_only_where_latex_needs_them() {
        assert_eq!(tidy("x ^ { 2 } + 1 = y"), "x^{2}+1=y");
        assert_eq!(tidy(r"\alpha x + \sin  x"), r"\alpha x+\sin x");
        assert_eq!(tidy(r"\frac { a } { b }"), r"\frac{a}{b}");
    }
}
