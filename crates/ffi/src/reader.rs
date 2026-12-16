//! The reader view, reading aloud, looking up and translating for the Android app (core
//! `reader`, `speech`, `lookup`, pkg2 R): the scripts to run in the page, what their answers
//! say, the reader page, sentences to speak, Wikipedia / Wiktionary through the app's own
//! fetcher (no n0te server: the tablet asks them directly).

use std::sync::{Arc, Mutex};

use n0te_core::lookup::{self, Cache, Found, Meaning, Summary};
use n0te_core::reader::{self, Look, Paper};
use n0te_core::speech::{self, Sentence};

// --- Leseansicht ---------------------------------------------------------------------------------

/// The script asking a loaded page whether it has an article ([`web_reader_check`]).
#[uniffi::export]
pub fn web_reader_check_script() -> String {
    reader::check_script()
}

/// What a page says of itself: an article (the book is offered), n0te's reader page, its language.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiReaderCheck {
    pub readable: bool,
    pub reader: bool,
    pub lang: String,
}

/// The answer of [`web_reader_check_script`] (null: none).
#[uniffi::export]
pub fn web_reader_check(answer: String) -> Option<FfiReaderCheck> {
    reader::parse_check(&answer).map(|c| FfiReaderCheck { readable: c.readable, reader: c.reader, lang: c.lang })
}

/// The script that lets Readability find the page's article ([`web_reader_page`]).
#[uniffi::export]
pub fn web_reader_extract_script() -> String {
    reader::extract_script()
}

/// The reader page for an article: its HTML, the address to load it with (as its base), title
/// and language.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiReaderPage {
    pub html: String,
    pub url: String,
    pub title: String,
    pub lang: String,
}

/// The design's colours for the reader page's "Design" colours (0xRRGGBB).
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct FfiPaper {
    pub dark: bool,
    pub background: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub border: u32,
    pub paper: u32,
}

/// The reader page from [`web_reader_extract_script`]'s answer, looking as `look` says (the
/// settings' key, core `Look::key`), the heading font's file if there is one; null when the
/// page had no article.
#[uniffi::export]
pub fn web_reader_page(answer: String, look: String, paper: FfiPaper, english: bool, head_font: Option<Vec<u8>>) -> Option<FfiReaderPage> {
    let a = reader::parse_article(&answer)?;
    let p = Paper { dark: paper.dark, background: paper.background, text: paper.text, muted: paper.muted, accent: paper.accent, border: paper.border, paper: paper.paper };
    let html = reader::page(&a, &Look::parse(&look), &p, english, head_font.as_deref());
    Some(FfiReaderPage { html, url: a.url, title: a.title, lang: a.lang })
}

/// How the reader page looks, as the "Aa" menu shows it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiReaderLook {
    /// The settings' key.
    pub key: String,
    /// Text size (px) and its step (0 smallest).
    pub px: u32,
    pub size: u8,
    pub steps: u8,
    /// "serif" / "sans", "narrow" / "normal" / "wide", "auto" / "light" / "sepia" / "dark".
    pub font: String,
    pub width: String,
    pub theme: String,
}

fn look_of(l: &Look) -> FfiReaderLook {
    FfiReaderLook { key: l.key(), px: l.px(), size: l.size, steps: reader::SIZES.len() as u8, font: l.font.key().into(), width: l.width.key().into(), theme: l.theme.key().into() }
}

/// The look kept as `key` (the default for "").
#[uniffi::export]
pub fn web_reader_look(key: String) -> FfiReaderLook {
    look_of(&Look::parse(&key))
}

/// The look `key` with one thing changed: "bigger", "smaller", or a font / width / theme name.
#[uniffi::export]
pub fn web_reader_look_with(key: String, change: String) -> FfiReaderLook {
    let l = Look::parse(&key);
    let l = match change.as_str() {
        "bigger" => l.step(true),
        "smaller" => l.step(false),
        c => Look::parse(&format!("{} {c}", l.key())),
    };
    look_of(&l)
}

/// The script that changes a reader page that shows to look `key` (in place).
#[uniffi::export]
pub fn web_reader_look_script(key: String) -> String {
    reader::look_script(&Look::parse(&key))
}

// --- Vorlesen ------------------------------------------------------------------------------------

/// A sentence to read: its block and place in the page (UTF-16), its words.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiSentence {
    pub block: u32,
    pub start: u32,
    pub end: u32,
    pub text: String,
}

/// The script that marks the page's text blocks and hands them over: the whole (reader article
/// or main part) or what is selected ([`web_say_plan`]).
#[uniffi::export]
pub fn web_say_blocks_script(selection: bool) -> String {
    speech::blocks_script(selection)
}

/// Its answer as sentences to read, in order.
#[uniffi::export]
pub fn web_say_plan(answer: String) -> Vec<FfiSentence> {
    speech::plan(&answer).into_iter().map(|s| FfiSentence { block: s.block, start: s.start, end: s.end, text: s.text }).collect()
}

/// The script that marks `sentence` in the page (null: the mark goes) and brings it into view.
#[uniffi::export]
pub fn web_say_mark_script(sentence: Option<FfiSentence>, selection: bool) -> String {
    let s = sentence.map(|s| Sentence { block: s.block, start: s.start, end: s.end, text: s.text });
    speech::mark_script(s.as_ref(), selection)
}

/// The script that takes the mark and the blocks' numbers off the page.
#[uniffi::export]
pub fn web_say_clear_script() -> String {
    speech::clear_script()
}

/// The language to read in ("de"): the page's, what the text looks like, else `fallback`.
#[uniffi::export]
pub fn web_say_lang(page_lang: String, text: String, fallback: String) -> String {
    speech::voice_lang(&page_lang, &text, &fallback)
}

/// The speeds offered.
#[uniffi::export]
pub fn web_say_speeds() -> Vec<f32> {
    speech::SPEEDS.to_vec()
}

/// The speed after `v` (round).
#[uniffi::export]
pub fn web_say_next_speed(v: f32) -> f32 {
    speech::next_speed(v)
}

/// "1,25×".
#[uniffi::export]
pub fn web_say_speed_label(v: f32) -> String {
    speech::speed_label(v, false)
}

// --- Nachschlagen --------------------------------------------------------------------------------

/// The script asking for the page's selection ([`web_selection`]).
#[uniffi::export]
pub fn web_selection_script() -> String {
    lookup::selection_script()
}

/// What is selected: its text, its box in the view (CSS px) and the view's size, its language.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiSelection {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub view_w: f32,
    pub view_h: f32,
    pub lang: String,
}

/// The answer of [`web_selection_script`] (null: nothing selected).
#[uniffi::export]
pub fn web_selection(answer: String) -> Option<FfiSelection> {
    lookup::parse_selection(&answer).map(|s| FfiSelection { text: s.text, x: s.rect[0], y: s.rect[1], w: s.rect[2], h: s.rect[3], view_w: s.view[0], view_h: s.view[1], lang: s.lang })
}

/// What is looked up for a selection (null: nothing to look up).
#[uniffi::export]
pub fn web_lookup_query(selected: String) -> Option<String> {
    lookup::query(&selected)
}

/// Fetches a web address for a lookup (the app's own HTTPS, short timeouts, at most 2 MB):
/// its text, null when it failed.
#[uniffi::export(foreign)]
pub trait WebFetcher: Send + Sync {
    fn get(&self, url: String) -> Option<String>;
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiMeaning {
    pub kind: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiSummary {
    pub title: String,
    pub description: String,
    pub extract: String,
    pub url: String,
    pub thumb: String,
}

/// What a lookup found (both lists may be empty: nothing found).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiFound {
    pub query: String,
    pub lang: String,
    pub meanings: Vec<FfiMeaning>,
    pub summary: Option<FfiSummary>,
}

fn found_to(f: Found) -> FfiFound {
    FfiFound {
        query: f.query,
        lang: f.lang,
        meanings: f.meanings.into_iter().map(|m| FfiMeaning { kind: m.kind, lines: m.lines }).collect(),
        summary: f.summary.map(|s| FfiSummary { title: s.title, description: s.description, extract: s.extract, url: s.url, thumb: s.thumb }),
    }
}

fn found_from(f: FfiFound) -> Found {
    Found {
        query: f.query,
        lang: f.lang,
        meanings: f.meanings.into_iter().map(|m| Meaning { kind: m.kind, lines: m.lines }).collect(),
        summary: f.summary.map(|s| Summary { title: s.title, description: s.description, extract: s.extract, url: s.url, thumb: s.thumb }),
    }
}

/// Recent lookups (while the app runs).
static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// Looks `query` up for a page in language `lang` (core `lookup::run`: Wiktionary and Wikipedia,
/// the page's language, then German, then English) through `fetcher`; the recent ones from
/// memory. Blocking: call it off the main thread.
#[uniffi::export]
pub fn web_lookup(query: String, lang: String, fetcher: Arc<dyn WebFetcher>) -> FfiFound {
    let key_lang = reader::primary_lang(&lang);
    if let Some(f) = CACHE.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert_with(Cache::default).get(&query, &key_lang) {
        return found_to(f);
    }
    let f = lookup::run(&query, &lang, &|u: &str| fetcher.get(u.to_string()));
    if !f.is_empty() {
        CACHE.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert_with(Cache::default).put(&query, &key_lang, f.clone());
    }
    found_to(f)
}

/// The text box "Ins Notizbuch" puts on the page for what was found.
#[uniffi::export]
pub fn web_lookup_note(found: FfiFound) -> String {
    lookup::note_text(&found_from(found), false)
}

// --- Übersetzen ----------------------------------------------------------------------------------

/// A language to translate into or from: its code (ML Kit's) and German name.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiLang {
    pub code: String,
    pub name: String,
}

#[uniffi::export]
pub fn web_translate_langs() -> Vec<FfiLang> {
    lookup::LANGS.iter().map(|(c, de, _)| FfiLang { code: (*c).into(), name: (*de).into() }).collect()
}

/// A language's German name (the code when it isn't one offered).
#[uniffi::export]
pub fn web_lang_name(code: String) -> String {
    lookup::lang_name(&code, false)
}

/// The language a text is translated from: the page's (`tag`), else what `text` looks like
/// (null: can't tell, or none offered).
#[uniffi::export]
pub fn web_translate_source(tag: String, text: String) -> Option<String> {
    lookup::source_lang(&tag, &text).map(str::to_string)
}

/// The script taking the page's text pieces from `from` on ([`web_translate_pieces`]).
#[uniffi::export]
pub fn web_translate_take_script(from: u32) -> String {
    lookup::translate_take_script(from)
}

/// A piece of the page's text by its number.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiPiece {
    pub index: u32,
    pub text: String,
}

/// The pieces in an answer of [`web_translate_take_script`] (empty: none left).
#[uniffi::export]
pub fn web_translate_pieces(answer: String) -> Vec<FfiPiece> {
    lookup::parse_take(&answer).into_iter().map(|(index, text)| FfiPiece { index, text }).collect()
}

/// The script putting translated pieces into the page.
#[uniffi::export]
pub fn web_translate_put_script(pieces: Vec<FfiPiece>) -> String {
    lookup::translate_put_script(&pieces.into_iter().map(|p| (p.index, p.text)).collect::<Vec<_>>())
}

/// The script putting the page's original text back.
#[uniffi::export]
pub fn web_translate_undo_script() -> String {
    lookup::TRANSLATE_UNDO_JS.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(Mutex<Vec<String>>);
    impl WebFetcher for Fake {
        fn get(&self, url: String) -> Option<String> {
            self.0.lock().unwrap().push(url.clone());
            url.contains("de.wikipedia.org").then(|| r#"{"query":{"pages":[{"title":"Haus","extract":"Ein Gebäude.","fullurl":"https://de.wikipedia.org/wiki/Haus"}]}}"#.to_string())
        }
    }

    #[test]
    fn a_lookup_asks_directly_and_remembers() {
        let f = Arc::new(Fake(Mutex::new(Vec::new())));
        let found = web_lookup("Hausx".into(), "de-DE".into(), f.clone());
        assert_eq!(found.summary.as_ref().unwrap().title, "Haus");
        let asked = f.0.lock().unwrap().clone();
        assert!(asked.iter().all(|u| u.starts_with("https://de.wiktionary.org/") || u.starts_with("https://de.wikipedia.org/")), "{asked:?}");
        // The second time from memory.
        let again = web_lookup("hausx".into(), "de".into(), f.clone());
        assert_eq!(again, found);
        assert_eq!(f.0.lock().unwrap().len(), asked.len());
        assert!(web_lookup_note(found).contains("Quelle: Wikipedia"));
    }

    #[test]
    fn the_reader_page_and_its_look() {
        let answer = r#"{"title":"T","url":"https://a.de/x","content":"<p>Ein Satz.</p>"}"#.to_string();
        let paper = FfiPaper { dark: false, background: 0, text: 0xffffff, muted: 0x888888, accent: 0xff0000, border: 0x333333, paper: 0xfafafa };
        let p = web_reader_page(answer, "2 sans".into(), paper, false, None).unwrap();
        assert_eq!(p.url, "https://a.de/x");
        assert!(p.html.contains("data-font=\"sans\"") && p.html.contains("--size:16px"));
        let l = web_reader_look_with("4 serif normal auto".into(), "bigger".into());
        assert_eq!((l.px, l.size), (20, 5));
        assert_eq!(web_reader_look_with(l.key, "sepia".into()).theme, "sepia");
        assert_eq!(web_reader_look(String::new()).key, Look::default().key());
    }
}
