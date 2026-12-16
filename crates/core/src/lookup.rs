//! "Nachschlagen" and "Übersetzen" (0.51) for text selected on a web page, the same on every
//! device. Decentral: no n0te server. Looking up asks Wikipedia and Wiktionary directly from the
//! device, only when the person taps "Nachschlagen" (in the page's language, then German, then
//! English); translating runs on the device (Android: ML Kit with language packs downloaded
//! once; the apps say where it isn't there).
//!
//! Here: what is selected ([`SELECTION_JS`] → [`Selection`]), the addresses asked
//! ([`wikipedia_url`], [`wiktionary_url`]), reading their answers ([`parse_wikipedia`],
//! [`parse_wiktionary`]: untrusted JSON, plain text out, sizes limited), a small cache of recent
//! lookups ([`Cache`]), the text box for the notebook ([`note_text`]), a guess of a text's
//! language ([`guess_lang`]) and the scripts that translate a page in place and put it back
//! ([`TRANSLATE_TAKE_JS`], [`translate_put_script`], [`TRANSLATE_UNDO_JS`]).

use serde::Deserialize;
use serde_json::Value;

/// What is selected on the page: its text, where (page px of the view), the language there.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Selection {
    pub text: String,
    /// The selection's box in the view (CSS px): x, y, width, height; and the view's size.
    pub rect: [f32; 4],
    pub view: [f32; 2],
    /// The language where it is ("" unknown).
    pub lang: String,
}

/// Text taken from a selection at most (characters).
pub const MAX_SELECTION: usize = 4000;

/// The page's selection as JSON (`{text, x, y, w, h, vw, vh, lang}`; "" when nothing is
/// selected): its text (at most [`MAX_SELECTION`]), its box, the nearest language tag.
pub const SELECTION_JS: &str = "(function(){var w=window,d=document,s=w.getSelection();if(!s||!s.rangeCount||s.isCollapsed)return '';var t=String(s.toString()||'').slice(0,MAXSEL);if(!/\\S/.test(t))return '';\
var g=s.getRangeAt(0),b=g.getBoundingClientRect(),n=g.startContainer,e=n&&n.nodeType===1?n:(n&&n.parentElement),l='';while(e&&!l){l=e.getAttribute&&e.getAttribute('lang')||'';e=e.parentElement;}\
return JSON.stringify({text:t,x:b.left,y:b.top,w:b.width,h:b.height,vw:w.innerWidth,vh:w.innerHeight,lang:String(l).slice(0,35)});})()";

/// The script asking for the page's selection ([`SELECTION_JS`]).
pub fn selection_script() -> String {
    SELECTION_JS.replace("MAXSEL", &MAX_SELECTION.to_string())
}

/// [`SELECTION_JS`]'s answer (None: nothing selected, or no answer).
pub fn parse_selection(answer: &str) -> Option<Selection> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct S {
        text: String,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        vw: f32,
        vh: f32,
        lang: String,
    }
    let t = crate::reader::answer_text(answer);
    let s: S = serde_json::from_str(&t).ok()?;
    let text: String = s.text.chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t').take(MAX_SELECTION).collect();
    if text.trim().is_empty() {
        return None;
    }
    let f = |v: f32| if v.is_finite() { v.clamp(-100_000.0, 100_000.0) } else { 0.0 };
    Some(Selection { text, rect: [f(s.x), f(s.y), f(s.w).max(0.0), f(s.h).max(0.0)], view: [f(s.vw).max(0.0), f(s.vh).max(0.0)], lang: crate::reader::lang_tag(&s.lang) })
}

/// What is looked up from a selection: one line, punctuation around it off, at most 120
/// characters (None: nothing to look up).
pub fn query(selected: &str) -> Option<String> {
    let one: String = selected.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut t = one.trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '(' | ')' | '+' | '#'));
    // A bracket only when it has its partner.
    if t.matches('(').count() != t.matches(')').count() {
        t = t.trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '+' | '#'));
    }
    if t.is_empty() || !t.chars().any(char::is_alphabetic) {
        return None;
    }
    Some(t.chars().take(120).collect())
}

/// A single word (Wiktionary is asked too).
pub fn is_word(q: &str) -> bool {
    !q.is_empty() && q.chars().count() <= 40 && !q.contains(' ') && q.chars().all(|c| c.is_alphabetic() || matches!(c, '-' | '\'' | '’'))
}

/// The Wikipedias asked (beyond these the page's language is left out: an address for a
/// language without its own Wikipedia would fail).
pub const WIKI_LANGS: &[&str] = &[
    "de", "en", "fr", "es", "it", "nl", "pl", "pt", "sv", "da", "no", "nb", "fi", "cs", "sk", "sl", "hr", "sr", "hu", "ro", "bg", "el", "tr", "ru", "uk", "be", "lt", "lv", "et", "ca", "eu", "gl", "ga", "cy", "is", "lb", "ar", "he", "fa", "hi", "bn", "ur", "id", "ms", "vi", "th", "ja", "ko", "zh", "sq", "mk", "bs", "eo", "la", "af", "sw",
];

/// The languages to ask in, in order: the selection's (or the page's), then German, then
/// English; only those with a Wikipedia ([`WIKI_LANGS`]; "nb" is asked as "no").
pub fn langs(lang: &str) -> Vec<&'static str> {
    let p = crate::reader::primary_lang(lang);
    let mut out: Vec<&'static str> = Vec::new();
    let p = if p == "nb" { "no".to_string() } else { p };
    if let Some(l) = WIKI_LANGS.iter().find(|l| **l == p) {
        out.push(l);
    }
    for l in ["de", "en"] {
        if !out.contains(&l) {
            out.push(l);
        }
    }
    out
}

/// `s` for a web address's query part (UTF-8, everything but letters, digits and `-._~`
/// percent-encoded).
pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Wikipedia in `lang`: the best page for `q` (its title, short description, first sentences,
/// a picture, its address) in one request (the search finds forms like "Häusern" too).
pub fn wikipedia_url(lang: &str, q: &str) -> Option<String> {
    let l = WIKI_LANGS.iter().find(|l| **l == lang)?;
    Some(format!(
        "https://{l}.wikipedia.org/w/api.php?action=query&format=json&formatversion=2&redirects=1&prop=extracts%7Cpageimages%7Cinfo%7Cdescription&exintro=1&explaintext=1&exsentences=4&exlimit=1&piprop=thumbnail&pithumbsize=320&inprop=url&generator=search&gsrlimit=1&gsrsearch={}",
        url_encode(q)
    ))
}

/// Wiktionary for word `w`: German words from the German one (its meanings), English and other
/// words from the English one (its definitions); None for other languages.
pub fn wiktionary_url(lang: &str, w: &str) -> Option<String> {
    if !is_word(w) {
        return None;
    }
    match lang {
        "de" => Some(format!("https://de.wiktionary.org/w/api.php?action=query&format=json&formatversion=2&redirects=1&prop=extracts&explaintext=1&titles={}", url_encode(w))),
        "en" => Some(format!("https://en.wiktionary.org/api/rest_v1/page/definition/{}", url_encode(w))),
        _ => None,
    }
}

/// The most an answer from Wikipedia or Wiktionary may be (bytes; more is not read).
pub const MAX_ANSWER: usize = 2 * 1024 * 1024;

/// A Wikipedia page as the card shows it (plain text).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Summary {
    pub title: String,
    pub description: String,
    pub extract: String,
    /// Its address (a Wikipedia page).
    pub url: String,
    /// A small picture (a web address; "" none).
    pub thumb: String,
}

/// Text from outside, made plain: control characters out, spaces collapsed, at most `max`
/// characters (an ellipsis then).
pub fn plain(s: &str, max: usize) -> String {
    let mut out = String::new();
    for w in s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    if out.chars().count() > max {
        out = out.chars().take(max.saturating_sub(1)).collect::<String>().trim_end().to_string() + "…";
    }
    out
}

/// HTML from outside (Wiktionary's definitions) as plain text: tags and styles out, the common
/// references read.
pub fn html_text(s: &str) -> String {
    let mut s = s.to_string();
    // What a style or script holds isn't text.
    for t in ["style", "script"] {
        while let Some(a) = s.to_ascii_lowercase().find(&format!("<{t}")) {
            let lower = s.to_ascii_lowercase();
            let e = lower[a..].find(&format!("</{t}>")).map_or(s.len(), |e| a + e + t.len() + 3);
            s.replace_range(a..e, " ");
        }
    }
    crate::reader::text_of(&s)
}

fn is_wiki_address(u: &str, site: &str) -> bool {
    let l = u.trim().to_ascii_lowercase();
    l.starts_with("https://") && l[8..].split('/').next().is_some_and(|h| h.ends_with(site) && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
}

/// Wikipedia's answer ([`wikipedia_url`]): the page found, or None (nothing found, an error,
/// not an answer).
pub fn parse_wikipedia(json: &str) -> Option<Summary> {
    if json.len() > MAX_ANSWER {
        return None;
    }
    let v: Value = serde_json::from_str(json).ok()?;
    let page = v.get("query")?.get("pages")?.as_array()?.iter().find(|p| p.get("missing").is_none() && p.get("invalid").is_none())?;
    let s = |k: &str| page.get(k).and_then(Value::as_str).unwrap_or_default();
    let url = s("fullurl");
    let thumb = page.get("thumbnail").and_then(|t| t.get("source")).and_then(Value::as_str).unwrap_or_default();
    let out = Summary {
        title: plain(s("title"), 200),
        description: plain(s("description"), 200),
        extract: plain(s("extract"), 900),
        url: if is_wiki_address(url, ".wikipedia.org") { url.trim().to_string() } else { String::new() },
        thumb: if is_wiki_address(thumb, ".wikimedia.org") { thumb.trim().to_string() } else { String::new() },
    };
    (!out.title.is_empty() && (!out.extract.is_empty() || !out.description.is_empty())).then_some(out)
}

/// A word's meanings of one kind ("Substantiv, n" / "Noun"), as Wiktionary gives them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Meaning {
    pub kind: String,
    pub lines: Vec<String>,
}

/// Wiktionary's answer ([`wiktionary_url`] in `lang`) for a page in language `page_lang`:
/// at most 3 kinds with 5 meanings each (none: nothing found).
pub fn parse_wiktionary(lang: &str, page_lang: &str, json: &str) -> Vec<Meaning> {
    if json.len() > MAX_ANSWER {
        return Vec::new();
    }
    let Ok(v) = serde_json::from_str::<Value>(json) else { return Vec::new() };
    let mut out = match lang {
        "de" => de_meanings(&v),
        "en" => en_meanings(&v, &crate::reader::primary_lang(page_lang)),
        _ => Vec::new(),
    };
    out.retain(|m| !m.lines.is_empty());
    out.truncate(3);
    out
}

/// The German Wiktionary's page text: the first language part (German first), its kinds
/// ("=== Substantiv, n ===") with their "Bedeutungen:" lines ("[1] …").
fn de_meanings(v: &Value) -> Vec<Meaning> {
    let Some(page) = v.get("query").and_then(|q| q.get("pages")).and_then(Value::as_array).and_then(|p| p.first()) else { return Vec::new() };
    if page.get("missing").is_some() {
        return Vec::new();
    }
    let text = page.get("extract").and_then(Value::as_str).unwrap_or_default();
    // Language parts: "== Haus (Deutsch) ==".
    let mut parts: Vec<(String, Vec<&str>)> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("== ") && t.ends_with(" ==") && !t.starts_with("===") {
            parts.push((t.to_string(), Vec::new()));
        } else if let Some(p) = parts.last_mut() {
            p.1.push(t);
        }
    }
    let part = parts.iter().find(|(h, _)| h.contains("(Deutsch)")).or_else(|| parts.first());
    let Some((_, lines)) = part else { return Vec::new() };
    let mut out: Vec<Meaning> = Vec::new();
    let mut in_meanings = false;
    for t in lines {
        if t.starts_with("===") {
            out.push(Meaning { kind: plain(t.trim_matches('='), 60), lines: Vec::new() });
            in_meanings = false;
        } else if *t == "Bedeutungen:" {
            in_meanings = true;
        } else if in_meanings {
            if t.starts_with('[') {
                if let Some(m) = out.last_mut()
                    && m.lines.len() < 5
                {
                    let body = t.split_once(']').map_or(*t, |(_, b)| b).trim();
                    if !body.is_empty() {
                        m.lines.push(plain(body, 300));
                    }
                }
            } else if t.ends_with(':') {
                in_meanings = false;
            }
        }
    }
    out
}

/// The English Wiktionary's definitions: the page's language first, else English, else the
/// first there is.
fn en_meanings(v: &Value, page_lang: &str) -> Vec<Meaning> {
    let Some(obj) = v.as_object() else { return Vec::new() };
    let pick = obj.get(page_lang).or_else(|| obj.get("en")).or_else(|| obj.values().next());
    let Some(list) = pick.and_then(Value::as_array) else { return Vec::new() };
    list.iter()
        .take(6)
        .map(|e| {
            let kind = plain(e.get("partOfSpeech").and_then(Value::as_str).unwrap_or_default(), 60);
            let lines = e
                .get("definitions")
                .and_then(Value::as_array)
                .map(|d| d.iter().filter_map(|x| x.get("definition").and_then(Value::as_str)).map(|h| plain(&html_text(h), 300)).filter(|s| !s.is_empty()).take(5).collect())
                .unwrap_or_default();
            Meaning { kind, lines }
        })
        .collect()
}

/// What a lookup found: Wiktionary's meanings and Wikipedia's page (either may be missing), in
/// which language.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Found {
    pub query: String,
    pub lang: String,
    pub meanings: Vec<Meaning>,
    pub summary: Option<Summary>,
}

impl Found {
    pub fn is_empty(&self) -> bool {
        self.meanings.is_empty() && self.summary.is_none()
    }
}

/// How long a whole lookup may ask at most (the next language isn't asked after that).
pub const LOOKUP_TIME: std::time::Duration = std::time::Duration::from_secs(14);

/// Looks `query` up for a page (or selection) in language `lang`: in each of [`langs`] in turn
/// Wiktionary (a single word, German or English) and Wikipedia, until one finds something;
/// `fetch` gets an address's answer (the app's own HTTPS, None when it failed). Nothing goes
/// anywhere but to Wikipedia and Wiktionary.
pub fn run(query: &str, lang: &str, fetch: &dyn Fn(&str) -> Option<String>) -> Found {
    let started = std::time::Instant::now();
    for l in langs(lang) {
        if started.elapsed() > LOOKUP_TIME {
            break;
        }
        let meanings = wiktionary_url(l, query).and_then(|u| fetch(&u)).map(|j| parse_wiktionary(l, lang, &j)).unwrap_or_default();
        let summary = wikipedia_url(l, query).and_then(|u| fetch(&u)).and_then(|j| parse_wikipedia(&j));
        if !meanings.is_empty() || summary.is_some() {
            return Found { query: query.to_string(), lang: l.to_string(), meanings, summary };
        }
    }
    Found { query: query.to_string(), ..Found::default() }
}

/// The text box "Ins Notizbuch" puts on the page: the word, what was found, where from.
pub fn note_text(f: &Found, english: bool) -> String {
    let mut out = String::new();
    match &f.summary {
        Some(s) => {
            out.push_str(&s.title);
            if !s.description.is_empty() {
                out.push_str(&format!(" – {}", s.description));
            }
            out.push('\n');
        }
        None => out.push_str(&format!("{}\n", f.query)),
    }
    for m in f.meanings.iter().take(2) {
        if !m.kind.is_empty() {
            out.push_str(&format!("{}:\n", m.kind));
        }
        for (i, l) in m.lines.iter().take(3).enumerate() {
            out.push_str(&format!("{}. {l}\n", i + 1));
        }
    }
    if let Some(s) = &f.summary {
        if !s.extract.is_empty() {
            out.push_str(&s.extract);
            out.push('\n');
        }
        if !s.url.is_empty() {
            out.push_str(&format!("{} {}", if english { "Source: Wikipedia," } else { "Quelle: Wikipedia," }, s.url));
        }
    } else if !f.meanings.is_empty() {
        out.push_str(if english { "Source: Wiktionary" } else { "Quelle: Wiktionary" });
    }
    out.trim_end().to_string()
}

/// Recent lookups, kept in memory while the app runs (the newest [`Cache::SIZE`]).
#[derive(Debug, Default, Clone)]
pub struct Cache {
    items: Vec<(String, Found)>,
}

impl Cache {
    pub const SIZE: usize = 40;

    fn key(query: &str, lang: &str) -> String {
        format!("{}|{}", lang, query.to_lowercase())
    }

    pub fn get(&mut self, query: &str, lang: &str) -> Option<Found> {
        let k = Self::key(query, lang);
        let i = self.items.iter().position(|(key, _)| *key == k)?;
        let item = self.items.remove(i);
        let found = item.1.clone();
        self.items.push(item);
        Some(found)
    }

    pub fn put(&mut self, query: &str, lang: &str, found: Found) {
        let k = Self::key(query, lang);
        self.items.retain(|(key, _)| *key != k);
        self.items.push((k, found));
        if self.items.len() > Self::SIZE {
            self.items.remove(0);
        }
    }
}

// --- the language of a text ----------------------------------------------------------------------

/// Frequent short words per language (for [`guess_lang`]).
const STOPWORDS: &[(&str, &[&str])] = &[
    ("de", &["der", "die", "und", "das", "ist", "nicht", "ein", "eine", "mit", "auf", "den", "von", "zu", "sich", "dem", "des", "auch", "wird", "sind", "für", "wie", "oder", "aber", "ich", "wir", "sie", "es"]),
    ("en", &["the", "and", "of", "to", "is", "in", "that", "it", "for", "with", "as", "was", "on", "are", "be", "this", "by", "not", "you", "or", "from", "have", "but", "they"]),
    ("fr", &["le", "la", "les", "et", "des", "est", "un", "une", "du", "que", "pour", "dans", "qui", "pas", "sur", "au", "avec", "il", "elle", "nous", "vous", "ce", "sont"]),
    ("es", &["el", "la", "los", "las", "y", "que", "es", "en", "un", "una", "por", "con", "para", "del", "se", "no", "su", "al", "lo", "como", "más", "pero"]),
    ("it", &["il", "la", "che", "di", "e", "è", "un", "una", "per", "non", "del", "della", "con", "sono", "gli", "le", "si", "da", "nel", "come", "ma", "anche"]),
    ("nl", &["de", "het", "een", "en", "van", "is", "dat", "niet", "op", "te", "zijn", "met", "voor", "er", "maar", "ook", "als", "bij", "wordt", "naar"]),
    ("pt", &["o", "a", "os", "as", "e", "que", "é", "um", "uma", "de", "do", "da", "em", "para", "com", "não", "por", "se", "mais", "dos", "das", "mas"]),
    ("pl", &["i", "w", "się", "nie", "na", "że", "jest", "to", "z", "do", "jak", "ale", "co", "są", "od", "po", "tak", "dla", "czy", "jego"]),
    ("tr", &["ve", "bir", "bu", "da", "de", "için", "ile", "çok", "ne", "gibi", "daha", "olarak", "var", "ama", "değil", "en", "kadar", "sonra"]),
    ("sv", &["och", "att", "det", "som", "en", "är", "av", "för", "med", "till", "den", "har", "inte", "om", "ett", "på", "jag", "men"]),
];

/// The language a text is most likely in ("de", "en" …; None when it can't tell): its frequent
/// short words, or its script (Cyrillic → "ru", Greek, Arabic, Hebrew, Chinese, Japanese,
/// Korean, Thai).
pub fn guess_lang(text: &str) -> Option<&'static str> {
    let sample: String = text.chars().take(4000).collect();
    let mut scripts = [0usize; 8];
    for c in sample.chars() {
        let i = match c as u32 {
            0x0400..=0x04ff => 0,
            0x0370..=0x03ff => 1,
            0x0600..=0x06ff => 2,
            0x0590..=0x05ff => 3,
            0x3040..=0x30ff => 4,
            0x4e00..=0x9fff => 5,
            0xac00..=0xd7af => 6,
            0x0e00..=0x0e7f => 7,
            _ => continue,
        };
        scripts[i] += 1;
    }
    let letters = sample.chars().filter(|c| c.is_alphabetic()).count().max(1);
    if let Some((i, n)) = scripts.iter().enumerate().max_by_key(|(_, n)| **n)
        && *n * 3 > letters
    {
        // Kana among Chinese characters: Japanese.
        if i == 5 && scripts[4] > 0 {
            return Some("ja");
        }
        return Some(["ru", "el", "ar", "he", "ja", "zh", "ko", "th"][i]);
    }
    let words: Vec<String> = sample.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    if words.len() < 3 {
        return None;
    }
    let (lang, hits) = STOPWORDS.iter().map(|(l, sw)| (*l, words.iter().filter(|w| sw.contains(&w.as_str())).count())).max_by_key(|(_, n)| *n)?;
    (hits * 10 >= words.len().min(200) && hits >= 2).then_some(lang)
}

// --- translating a page in place (Android; the desktop has no translator yet) -------------------

/// The languages to translate into and from (codes ML Kit and the settings use), with their
/// German and English names.
pub const LANGS: &[(&str, &str, &str)] = &[
    ("de", "Deutsch", "German"),
    ("en", "Englisch", "English"),
    ("fr", "Französisch", "French"),
    ("es", "Spanisch", "Spanish"),
    ("it", "Italienisch", "Italian"),
    ("nl", "Niederländisch", "Dutch"),
    ("pl", "Polnisch", "Polish"),
    ("pt", "Portugiesisch", "Portuguese"),
    ("tr", "Türkisch", "Turkish"),
    ("uk", "Ukrainisch", "Ukrainian"),
    ("ru", "Russisch", "Russian"),
    ("ar", "Arabisch", "Arabic"),
    ("fa", "Persisch", "Persian"),
    ("sv", "Schwedisch", "Swedish"),
    ("da", "Dänisch", "Danish"),
    ("no", "Norwegisch", "Norwegian"),
    ("fi", "Finnisch", "Finnish"),
    ("cs", "Tschechisch", "Czech"),
    ("hu", "Ungarisch", "Hungarian"),
    ("ro", "Rumänisch", "Romanian"),
    ("el", "Griechisch", "Greek"),
    ("hr", "Kroatisch", "Croatian"),
    ("bg", "Bulgarisch", "Bulgarian"),
    ("zh", "Chinesisch", "Chinese"),
    ("ja", "Japanisch", "Japanese"),
    ("ko", "Koreanisch", "Korean"),
    ("vi", "Vietnamesisch", "Vietnamese"),
    ("hi", "Hindi", "Hindi"),
];

/// A language's name ("Englisch"; the code itself when it isn't one of [`LANGS`]).
pub fn lang_name(code: &str, english: bool) -> String {
    let p = crate::reader::primary_lang(code);
    let p = if p == "nb" { "no".to_string() } else { p };
    LANGS.iter().find(|(c, _, _)| *c == p).map(|(_, de, en)| if english { en.to_string() } else { de.to_string() }).unwrap_or(p)
}

/// The language a page is translated from: the page's (or the selection's), else what its text
/// looks like; None when it can't tell or can't be translated.
pub fn source_lang(tag: &str, text: &str) -> Option<&'static str> {
    let p = crate::reader::primary_lang(tag);
    let p = if p == "nb" { "no".to_string() } else { p };
    if let Some((c, _, _)) = LANGS.iter().find(|(c, _, _)| *c == p) {
        return Some(c);
    }
    guess_lang(text).and_then(|g| LANGS.iter().find(|(c, _, _)| *c == g).map(|(c, _, _)| *c))
}

/// Texts handed over for translating in one go at most (and characters).
pub const TRANSLATE_BATCH: usize = 40;
pub const TRANSLATE_CHARS: usize = 4000;

/// Takes the page's text pieces for translating: JSON `[[number, text], …]`, at most
/// [`TRANSLATE_BATCH`] pieces or about [`TRANSLATE_CHARS`] characters from piece `from` on
/// (`[]`: none left). The pieces (text nodes with letters, not in scripts, code or fields) are
/// kept with the page (`window[Symbol.for('n0te.tr')]`) with their original text, for
/// [`translate_put_script`] and [`TRANSLATE_UNDO_JS`].
pub const TRANSLATE_TAKE_JS: &str = r#"(function(from){var w=window,d=document,K=Symbol.for('n0te.tr'),st=w[K];
if(!st||st.doc!==d||from===0){if(st&&st.doc===d){st.nodes.forEach(function(n,i){if(n.isConnected&&st.done[i])n.data=st.orig[i];});}
st={doc:d,nodes:[],orig:[],done:[]};w[K]=st;var tw=d.createTreeWalker(d.body||d.documentElement,NodeFilter.SHOW_TEXT,{acceptNode:function(n){
for(var p=n.parentElement;p;p=p.parentElement){if(/^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|CODE|PRE|KBD|SAMP|TEXTAREA|INPUT|SELECT|OPTION|SVG|MATH)$/i.test(p.tagName)||p.isContentEditable||p.getAttribute('translate')==='no'||p.hasAttribute('data-n0te-say-hl'))return NodeFilter.FILTER_REJECT;}
return /\p{L}{2}/u.test(n.data)?NodeFilter.FILTER_ACCEPT:NodeFilter.FILTER_REJECT;}}),n;
while((n=tw.nextNode())&&st.nodes.length<20000){st.nodes.push(n);st.orig.push(n.data);st.done.push(false);}}
var out=[],chars=0;for(var i=from;i<st.nodes.length&&out.length<BATCH&&chars<CHARS;i++){var t=st.orig[i].slice(0,2000);out.push([i,t]);chars+=t.length;}
return JSON.stringify(out);})"#;

/// The script for [`TRANSLATE_TAKE_JS`] from piece `from` on.
pub fn translate_take_script(from: u32) -> String {
    format!("{}({from})", TRANSLATE_TAKE_JS.replace("BATCH", &TRANSLATE_BATCH.to_string()).replace("CHARS", &TRANSLATE_CHARS.to_string()))
}

/// A batch of pieces from [`TRANSLATE_TAKE_JS`]: (number, text).
pub fn parse_take(answer: &str) -> Vec<(u32, String)> {
    serde_json::from_str::<Vec<(u32, String)>>(&crate::reader::answer_text(answer)).unwrap_or_default().into_iter().take(TRANSLATE_BATCH).collect()
}

/// The script that puts translated pieces into the page (by number; the text as JSON data;
/// spaces around a piece stay as they were).
pub fn translate_put_script(pieces: &[(u32, String)]) -> String {
    let data: Vec<(u32, String)> = pieces.iter().take(TRANSLATE_BATCH).map(|(i, t)| (*i, t.chars().take(4000).collect())).collect();
    let json = serde_json::to_string(&data).unwrap_or_else(|_| "[]".into()).replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029");
    format!(
        "(function(p){{var st=window[Symbol.for('n0te.tr')];if(!st||st.doc!==document)return 0;var k=0;p.forEach(function(x){{var i=x[0],n=st.nodes[i];if(!n||!n.isConnected)return;var o=st.orig[i],a=o.match(/^\\s*/)[0],b=o.match(/\\s*$/)[0];n.data=a+String(x[1]).trim()+b;st.done[i]=true;k++;}});return k;}})({json})"
    )
}

/// Puts the page's original text back ("Original").
pub const TRANSLATE_UNDO_JS: &str = "(function(){var w=window,K=Symbol.for('n0te.tr'),st=w[K];if(!st||st.doc!==document)return 0;var k=0;st.nodes.forEach(function(n,i){if(n.isConnected&&st.done[i]){n.data=st.orig[i];k++;}});delete w[K];return k;})()";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_comes_as_its_text_and_box() {
        let a = r#""{\"text\":\"Rust\\u0001 \",\"x\":10.5,\"y\":20,\"w\":40,\"h\":18,\"vw\":800,\"vh\":600,\"lang\":\"de-DE\"}""#;
        let s = parse_selection(a).unwrap();
        assert_eq!(s.text, "Rust ");
        assert_eq!(s.rect, [10.5, 20.0, 40.0, 18.0]);
        assert_eq!(s.lang, "de-DE");
        assert!(parse_selection("\"\"").is_none() && parse_selection("").is_none() && parse_selection(r#"{"text":"   "}"#).is_none());
        let s = parse_selection(r#"{"text":"x","x":1e30,"w":-5,"lang":"<x>"}"#).unwrap();
        assert_eq!(s.rect[0], 100_000.0);
        assert_eq!(s.rect[2], 0.0);
        assert!(s.lang.is_empty());
        assert!(selection_script().contains(".slice(0,4000)"));
    }

    #[test]
    fn what_is_looked_up() {
        assert_eq!(query("  „Häusern“, ").as_deref(), Some("Häusern"));
        assert_eq!(query("Rust (Programmiersprache)\n").as_deref(), Some("Rust (Programmiersprache)"));
        assert_eq!(query("C++").as_deref(), Some("C++"));
        assert_eq!(query("1234 ..."), None);
        assert!(is_word("Haus") && is_word("E-Mail") && !is_word("zwei Wörter") && !is_word("x1"));
        assert_eq!(langs("fr-CA"), ["fr", "de", "en"]);
        assert_eq!(langs("xx"), ["de", "en"]);
        assert_eq!(langs("en"), ["en", "de"]);
        assert_eq!(langs("nb-NO"), ["no", "de", "en"]);
        assert_eq!(url_encode("Häuser & Co/?"), "H%C3%A4user%20%26%20Co%2F%3F");
        let u = wikipedia_url("de", "Häusern").unwrap();
        assert!(u.starts_with("https://de.wikipedia.org/w/api.php?") && u.ends_with("gsrsearch=H%C3%A4usern"));
        assert!(wikipedia_url("evil.com/x", "a").is_none());
        assert!(wiktionary_url("de", "Haus").unwrap().ends_with("titles=Haus"));
        assert_eq!(wiktionary_url("en", "house").unwrap(), "https://en.wiktionary.org/api/rest_v1/page/definition/house");
        assert!(wiktionary_url("fr", "maison").is_none() && wiktionary_url("de", "zwei Wörter").is_none());
    }

    #[test]
    fn wikipedia_answers_are_read_carefully() {
        let ok = r#"{"batchcomplete":true,"query":{"pages":[{"pageid":499237,"ns":0,"title":"Häusern","index":1,"extract":"Häusern ([ˈhɔɪ̯zɐn] ) ist eine Gemeinde\nim Landkreis Waldshut.","thumbnail":{"source":"https://upload.wikimedia.org/x.png","width":320,"height":339},"fullurl":"https://de.wikipedia.org/wiki/H%C3%A4usern","description":"Gemeinde in Baden-Württemberg"}]}}"#;
        let s = parse_wikipedia(ok).unwrap();
        assert_eq!(s.title, "Häusern");
        assert_eq!(s.extract, "Häusern ([ˈhɔɪ̯zɐn] ) ist eine Gemeinde im Landkreis Waldshut.");
        assert_eq!(s.url, "https://de.wikipedia.org/wiki/H%C3%A4usern");
        assert_eq!(s.thumb, "https://upload.wikimedia.org/x.png");
        // Hostile or odd answers.
        let evil = r#"{"query":{"pages":[{"title":"X","extract":"<script>alert(1)</script>","fullurl":"javascript:alert(1)","thumbnail":{"source":"https://evil.example/x.png"}}]}}"#;
        let s = parse_wikipedia(evil).unwrap();
        assert!(s.url.is_empty() && s.thumb.is_empty(), "only Wikipedia's own addresses");
        assert_eq!(s.extract, "<script>alert(1)</script>", "plain text: the apps never read it as HTML");
        assert!(parse_wikipedia(r#"{"batchcomplete":true}"#).is_none());
        assert!(parse_wikipedia(r#"{"query":{"pages":[{"title":"x","missing":true}]}}"#).is_none());
        assert!(parse_wikipedia("not json").is_none() && parse_wikipedia("[]").is_none() && parse_wikipedia(r#"{"query":{"pages":{}}}"#).is_none());
        let huge = format!(r#"{{"query":{{"pages":[{{"title":"T","extract":"{}"}}]}}}}"#, "a ".repeat(5000));
        assert!(parse_wikipedia(&huge).unwrap().extract.chars().count() <= 900);
    }

    #[test]
    fn wiktionary_answers_give_meanings() {
        let de = r#"{"batchcomplete":true,"query":{"pages":[{"pageid":1119,"ns":0,"title":"Haus","extract":"\n== Haus (Deutsch) ==\n\n\n=== Substantiv, n ===\n\nAnmerkung:\nDativ\nWorttrennung:\nHaus, Plural: Häu·ser\nBedeutungen:\n[1] zu einem bestimmten Zweck erbautes Gebäude\n[2] zum Wohnen dienendes Gebäude\n[3] drei\n[4] vier\n[5] fünf\n[6] sechs\nAbkürzungen:\nH.\nHerkunft:\n[1] nicht das\n\n== Haus (Englisch) ==\n=== Substantiv ===\nBedeutungen:\n[1] english"}]}}"#;
        let m = parse_wiktionary("de", "de", de);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].kind, "Substantiv, n");
        assert_eq!(m[0].lines.len(), 5);
        assert_eq!(m[0].lines[0], "zu einem bestimmten Zweck erbautes Gebäude");
        assert!(parse_wiktionary("de", "de", r#"{"query":{"pages":[{"ns":0,"title":"xyzzyq","missing":true}]}}"#).is_empty());
        let en = r#"{"en":[{"partOfSpeech":"Noun","language":"English","definitions":[{"definition":""},{"definition":"A structure built or serving as an <a rel=\"mw:WikiLink\" href=\"/wiki/abode\">abode</a> of human beings. <style data-mw-deduplicate=\"x\">.mw-parser-output .defdate{font-size:smaller}</style>"}]}],"de":[{"partOfSpeech":"Noun","definitions":[{"definition":"<b>house</b>"}]}]}"#;
        let m = parse_wiktionary("en", "de-DE", en);
        assert_eq!(m[0].lines, ["house"], "the page's language first");
        let m = parse_wiktionary("en", "en", en);
        assert_eq!(m[0].kind, "Noun");
        assert_eq!(m[0].lines, ["A structure built or serving as an abode of human beings."]);
        assert!(parse_wiktionary("en", "en", "[1,2]").is_empty() && parse_wiktionary("fr", "fr", en).is_empty());
    }

    #[test]
    fn the_note_names_its_source_and_the_cache_keeps_the_newest() {
        let f = Found {
            query: "Haus".into(),
            lang: "de".into(),
            meanings: vec![Meaning { kind: "Substantiv, n".into(), lines: vec!["Gebäude".into(), "Wohnhaus".into()] }],
            summary: Some(Summary { title: "Haus".into(), description: "Gebäude".into(), extract: "Ein Haus ist ein Gebäude.".into(), url: "https://de.wikipedia.org/wiki/Haus".into(), thumb: String::new() }),
        };
        assert_eq!(note_text(&f, false), "Haus – Gebäude\nSubstantiv, n:\n1. Gebäude\n2. Wohnhaus\nEin Haus ist ein Gebäude.\nQuelle: Wikipedia, https://de.wikipedia.org/wiki/Haus");
        let only = Found { summary: None, ..f.clone() };
        assert!(note_text(&only, true).ends_with("Source: Wiktionary"));
        let mut c = Cache::default();
        for i in 0..50 {
            c.put(&format!("w{i}"), "de", f.clone());
        }
        assert!(c.get("w0", "de").is_none() && c.get("W49", "de").is_some() && c.get("w49", "en").is_none());
    }

    #[test]
    fn languages_are_guessed_from_words_or_script() {
        assert_eq!(guess_lang("Der Hund und die Katze sind nicht im Haus, aber es ist schön."), Some("de"));
        assert_eq!(guess_lang("The dog and the cat are not in the house, but it is nice."), Some("en"));
        assert_eq!(guess_lang("Le chien et la chatte sont dans la maison avec les enfants."), Some("fr"));
        assert_eq!(guess_lang("Собака и кошка дома."), Some("ru"));
        assert_eq!(guess_lang("これは日本語の文です。漢字もあります。"), Some("ja"));
        assert_eq!(guess_lang("这是中文句子。"), Some("zh"));
        assert_eq!(guess_lang("xyz qqq"), None);
        assert_eq!(source_lang("en-US", ""), Some("en"));
        assert_eq!(source_lang("", "Der Hund und die Katze sind im Haus."), Some("de"));
        assert_eq!(source_lang("xx", "zzz"), None);
        assert_eq!(lang_name("en-GB", false), "Englisch");
        assert_eq!(lang_name("nb", true), "Norwegian");
        assert_eq!(lang_name("qq", false), "qq");
    }

    #[test]
    fn translating_puts_text_in_as_data() {
        let t = translate_take_script(0);
        assert!(t.ends_with("})(0)") && t.contains("out.length<40") && t.contains("chars<4000"));
        assert_eq!(parse_take(r#""[[0,\"Hallo\"],[3,\"Welt\"]]""#), [(0, "Hallo".to_string()), (3, "Welt".to_string())]);
        assert!(parse_take("nope").is_empty());
        let p = translate_put_script(&[(2, "a\"b</script>\u{2028}".into())]);
        assert!(p.ends_with(r#"})([[2,"a\"b</script>\u2028"]])"#), "{p}");
    }
}
