//! Finding words in notes: handwriting as the tablet read it, typed text, headings, PDF text.
//! Forgiving: case, umlauts (ä = ae) and punctuation don't matter, and a slip of the recogniser
//! — one letter in five wrong, missing or extra — still matches.

/// `s` lower-cased, umlauts spelled out (ä → ae, ß → ss), everything but letters and digits a
/// single space.
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = true;
    for c in s.chars().flat_map(|c| c.to_lowercase()) {
        let rep: &str = match c {
            'ä' => "ae",
            'ö' => "oe",
            'ü' => "ue",
            'ß' => "ss",
            _ => "",
        };
        if !rep.is_empty() {
            out.push_str(rep);
            space = false;
        } else if c.is_alphanumeric() {
            out.push(c);
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    out.trim_end().to_string()
}

/// The words of a query, normalized.
pub fn words(query: &str) -> Vec<String> {
    normalize(query).split(' ').filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// How far `word` is from its best match anywhere inside `text` (edits: a letter wrong, missing
/// or extra), if within the slips allowed (one per five letters; short words exactly).
fn fuzzy_find(word: &str, text: &str) -> Option<usize> {
    if text.contains(word) {
        return Some(0);
    }
    let k = word.chars().count() / 5;
    if k == 0 {
        return None;
    }
    // Sellers: edit distance of `word` to any substring of `text`.
    let p: Vec<char> = word.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let mut prev: Vec<usize> = (0..=p.len()).collect();
    let mut best = usize::MAX;
    for &tc in &t {
        let mut cur = vec![0usize; p.len() + 1];
        for i in 1..=p.len() {
            let sub = prev[i - 1] + usize::from(p[i - 1] != tc);
            cur[i] = sub.min(prev[i] + 1).min(cur[i - 1] + 1);
        }
        best = best.min(cur[p.len()]);
        prev = cur;
    }
    (best <= k).then_some(best)
}

/// Whether all the query's `words` are in `text` (normalized), in any order: the slips it took
/// (0 = exact), or None.
pub fn score(words: &[String], text: &str) -> Option<usize> {
    if words.is_empty() {
        return None;
    }
    let mut total = 0;
    for w in words {
        total += fuzzy_find(w, text)?;
    }
    Some(total)
}

use crate::ink::Rect;

/// One thing found on a page: what kind, its text (as shown), where (page points), how well.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub kind: HitKind,
    pub text: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    /// Slips it took to match (0 = exact).
    pub slips: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitKind {
    /// Handwriting (as recognised).
    Ink,
    /// A typed text box or a text page.
    Text,
    /// A heading the user marked.
    Heading,
    /// The PDF behind the page.
    Pdf,
    /// A function in a coordinate system.
    Plot,
    /// What came from the web: a web page's text on a page made of it, a link card (pkg2 Q).
    Web,
}

/// A piece of text on a page a search looks at ([`crate::sheet::Sheet::search_texts`]): what
/// kind, its text (and the recogniser's other readings), the strokes it is made of (headings and
/// handwriting), where it is (page points).
#[derive(Debug, Clone, PartialEq)]
pub struct SearchText {
    pub kind: HitKind,
    pub text: String,
    pub alts: Vec<String>,
    pub strokes: Vec<String>,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// Where the query's `words` are among a page's `texts`: headings, handwriting (also as the
/// recogniser read it otherwise; a line whose strokes all belong to a heading that matched isn't
/// found a second time), typed text, coordinate systems. Best first, then top to bottom.
pub fn find(words: &[String], texts: &[SearchText]) -> Vec<Hit> {
    let mut out = Vec::new();
    if words.is_empty() {
        return out;
    }
    let mut in_heading = std::collections::HashSet::new();
    for t in texts.iter().filter(|t| t.kind == HitKind::Heading) {
        if let Some(slips) = score(words, &normalize(&t.text)) {
            in_heading.extend(t.strokes.iter().map(String::as_str));
            out.push(Hit { kind: HitKind::Heading, text: t.text.clone(), x0: t.x0, y0: t.y0, x1: t.x1, y1: t.y1, slips });
        }
    }
    for t in texts.iter().filter(|t| t.kind != HitKind::Heading) {
        if t.kind == HitKind::Ink && !t.strokes.is_empty() && t.strokes.iter().all(|s| in_heading.contains(s.as_str())) {
            continue;
        }
        let best = std::iter::once(&t.text).chain(t.alts.iter()).filter_map(|x| score(words, &normalize(x))).min();
        if let Some(slips) = best {
            out.push(Hit { kind: t.kind, text: t.text.clone(), x0: t.x0, y0: t.y0, x1: t.x1, y1: t.y1, slips });
        }
    }
    out.sort_by(|a, b| a.slips.cmp(&b.slips).then(a.y0.total_cmp(&b.y0)));
    out
}

/// The lines of a PDF page (its text layer, or what OCR read; PDF page points as printed) that
/// hold the query's `words`, where they lie on the page now: turned with a turned page, moved
/// down by space inserted above them ([`crate::notebook::SheetSpec::sheet_rect`]).
pub fn pdf_hits(words: &[String], lines: &[(String, Rect)], spec: &crate::notebook::SheetSpec) -> Vec<Hit> {
    lines
        .iter()
        .filter_map(|(text, r)| {
            let slips = score(words, &normalize(text))?;
            let s = spec.sheet_rect(*r);
            Some(Hit { kind: HitKind::Pdf, text: text.clone(), x0: s.x0, y0: s.y0, x1: s.x1, y1: s.y1, slips })
        })
        .collect()
}

/// Where the query's `words` (normalized, see [`words`]) stand in `text`: byte ranges, in
/// order, merged. Matched like the search does — case, umlauts (ä = ae) and punctuation don't
/// matter; a slip of the recogniser isn't marked.
pub fn emphasis(text: &str, words: &[String]) -> Vec<std::ops::Range<usize>> {
    // The text normalized char by char, each with the bytes of the character it came from.
    let mut norm: Vec<(char, usize, usize)> = Vec::new();
    for (i, c) in text.char_indices() {
        let end = i + c.len_utf8();
        for lc in c.to_lowercase() {
            let rep = match lc {
                'ä' => "ae",
                'ö' => "oe",
                'ü' => "ue",
                'ß' => "ss",
                _ => "",
            };
            if !rep.is_empty() {
                norm.extend(rep.chars().map(|r| (r, i, end)));
            } else if lc.is_alphanumeric() {
                norm.push((lc, i, end));
            } else {
                norm.push((' ', i, end));
            }
        }
    }
    let chars: Vec<char> = norm.iter().map(|n| n.0).collect();
    let mut found: Vec<std::ops::Range<usize>> = Vec::new();
    for w in words {
        let w: Vec<char> = w.chars().collect();
        if w.is_empty() || w.len() > chars.len() {
            continue;
        }
        let mut i = 0;
        while i + w.len() <= chars.len() {
            if chars[i..i + w.len()] == w[..] {
                found.push(norm[i].1..norm[i + w.len() - 1].2);
                i += w.len();
            } else {
                i += 1;
            }
        }
    }
    found.sort_by_key(|r| (r.start, r.end));
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for r in found {
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

/// At most about `max` characters of `text`, around its first marked word ("… context …").
pub fn excerpt(text: &str, words: &[String], max: usize) -> String {
    let text = text.trim();
    let n = text.chars().count();
    if n <= max {
        return text.to_string();
    }
    let first = emphasis(text, words).first().map(|r| text[..r.start].chars().count()).unwrap_or(0);
    let start = first.saturating_sub(max / 3).min(n - max);
    let body: String = text.chars().skip(start).take(max).collect();
    format!("{}{}{}", if start > 0 { "…" } else { "" }, body.trim(), if start + max < n { "…" } else { "" })
}

// --- the whole library ---------------------------------------------------------------------------

/// A page with something found, for the library's search: which sheet, its page number (side
/// pages carry their main page's) and side, its own title and first heading, the best hit (its
/// kind, a short piece of text around it, where it is on the page, its slips).
#[derive(Debug, Clone, PartialEq)]
pub struct PageFound {
    pub sheet_id: String,
    pub number: u32,
    pub side: i32,
    pub title: String,
    pub heading: String,
    pub kind: HitKind,
    pub snippet: String,
    pub rect: [f32; 4],
    pub slips: usize,
}

/// What the library's search found in one notebook: its pages in outline order.
#[derive(Debug, Clone, PartialEq)]
pub struct NotebookFound {
    pub notebook: String,
    pub title: String,
    pub folder: String,
    pub pages: Vec<PageFound>,
}

/// How long a snippet is (characters).
pub const SNIPPET: usize = 72;

/// Every notebook of the library, the one changed last first (the library's search goes through
/// them in this order, so what is worked on now shows first).
pub fn notebooks_by_recent(lib: &crate::store::Library) -> Vec<String> {
    let mut ids: Vec<(Option<std::time::SystemTime>, String)> = lib
        .notebook_ids()
        .unwrap_or_default()
        .into_iter()
        .map(|id| (lib.index_file(&id).ok().and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok()), id))
        .collect();
    ids.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    ids.into_iter().map(|(_, id)| id).collect()
}

/// What the pages of the library say, kept for the library's search: per sheet what a search
/// looks at and what OCR read (kept while the sheet's file keeps its size and time), per PDF
/// page its text layer (a PDF never changes). Searching again reads only what changed.
#[derive(Default)]
pub struct LibraryText {
    sheets: std::collections::HashMap<(String, String), (Option<std::time::SystemTime>, u64, std::sync::Arc<(Vec<SearchText>, Option<Vec<(String, Rect)>>)>)>,
    pdf: std::collections::HashMap<(String, u32), std::sync::Arc<Vec<(String, Rect)>>>,
}

impl LibraryText {
    /// Searches notebook `id` for `query`: every page (also in folded groups), its handwriting,
    /// headings, typed text, graphs and its PDF's text (`pdf_lines` reads a PDF page's text
    /// layer; a page without one is searched in what OCR read). None when nothing is found.
    pub fn search_notebook(&mut self, lib: &crate::store::Library, id: &str, query: &str, pdf_lines: &mut dyn FnMut(&str, u32) -> Vec<(String, Rect)>) -> Option<NotebookFound> {
        let w = words(query);
        if w.is_empty() {
            return None;
        }
        let nb = lib.load_notebook(id).ok()?;
        let mut pages = Vec::new();
        let mut number = 0;
        for row in nb.outline(true) {
            let crate::notebook::OutlineRow::Sheet { sheet_id, title, spec, left, right, .. } = row else { continue };
            number += 1;
            let sides = left.into_iter().enumerate().map(|(i, s)| (s.sheet_id, -(i as i32) - 1, s.spec)).collect::<Vec<_>>();
            let mut all: Vec<(String, i32, crate::notebook::SheetSpec)> = sides.into_iter().rev().collect();
            all.push((sheet_id, 0, spec));
            all.extend(right.into_iter().enumerate().map(|(i, s)| (s.sheet_id, i as i32 + 1, s.spec)));
            for (sheet, side, spec) in all {
                let texts = self.texts(lib, id, &sheet, if spec.width > 0.0 { spec.width } else { 595.0 });
                let mut hits = find(&w, &texts.0);
                if let Some((blob, page)) = &spec.pdf {
                    let layer = self.pdf.entry((blob.clone(), *page)).or_insert_with(|| std::sync::Arc::new(pdf_lines(blob, *page))).clone();
                    let lines: &[(String, Rect)] = if layer.is_empty() { texts.1.as_deref().unwrap_or(&[]) } else { &layer };
                    hits.extend(pdf_hits(&w, lines, &spec));
                    hits.sort_by(|a, b| a.slips.cmp(&b.slips).then(a.y0.total_cmp(&b.y0)));
                }
                let Some(best) = hits.into_iter().next() else { continue };
                let heading = texts.0.iter().find(|t| t.kind == HitKind::Heading && !t.text.trim().is_empty()).map(|t| t.text.clone()).unwrap_or_default();
                pages.push(PageFound {
                    sheet_id: sheet,
                    number,
                    side,
                    title: if side == 0 { title.clone() } else { String::new() },
                    heading,
                    kind: best.kind,
                    snippet: excerpt(&best.text, &w, SNIPPET),
                    rect: [best.x0, best.y0, best.x1, best.y1],
                    slips: best.slips,
                });
            }
        }
        (!pages.is_empty()).then(|| NotebookFound { notebook: id.to_string(), title: nb.title(), folder: nb.folder(), pages })
    }

    /// What sheet `sheet` says (read again only once its file changed).
    fn texts(&mut self, lib: &crate::store::Library, nb: &str, sheet: &str, width: f32) -> std::sync::Arc<(Vec<SearchText>, Option<Vec<(String, Rect)>>)> {
        let meta = lib.sheet_file(nb, sheet).ok().and_then(|p| std::fs::metadata(p).ok());
        let (time, len) = (meta.as_ref().and_then(|m| m.modified().ok()), meta.as_ref().map_or(0, |m| m.len()));
        let key = (nb.to_string(), sheet.to_string());
        if let Some((t, l, texts)) = self.sheets.get(&key)
            && *t == time
            && *l == len
        {
            return texts.clone();
        }
        let read = lib.load_sheet(nb, sheet).map(|s| (s.search_texts(width), s.pdf_ocr())).unwrap_or_default();
        let read = std::sync::Arc::new(read);
        self.sheets.insert(key, (time, len, read.clone()));
        read
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forgiving_matches() {
        assert_eq!(normalize("Grenzwert-Sätze: Übung 3!"), "grenzwert saetze uebung 3");
        let w = words("Grenzwert");
        assert_eq!(score(&w, &normalize("Der Grenzwert ist 2")), Some(0));
        // The recogniser read one letter wrong.
        assert_eq!(score(&w, &normalize("Der Grenzwerf ist 2")), Some(1));
        // Short words must match exactly; every word must be there.
        assert_eq!(score(&words("ist"), &normalize("isf")), None);
        assert_eq!(score(&words("Grenzwert Folge"), &normalize("Grenzwert der Reihe")), None);
        assert_eq!(score(&words("folge grenzwert"), &normalize("Grenzwert der Folge")), Some(0));
        assert_eq!(score(&words("Uebung"), &normalize("Übung 3")), Some(0));
        assert_eq!(score(&[], "x"), None);
    }

    #[test]
    fn pdf_hits_turn_with_a_turned_page_and_move_below_inserted_space() {
        use crate::notebook::{Background, SheetSpec};
        let lines = vec![("Grenzwerte".to_string(), Rect::new(50.0, 100.0, 150.0, 120.0))];
        let w = words("grenzwerte");
        // A4 turned a quarter clockwise: 842 × 595, the PDF's top-left corner at the top right.
        let turned = SheetSpec { width: 842.0, height: 595.0, pdf: Some(("b".repeat(64), 0)), turns: 1, ..SheetSpec::a4(Background::Blank) };
        assert_eq!(turned.pdf_size(), (595.0, 842.0));
        let h = &pdf_hits(&w, &lines, &turned)[0];
        assert_eq!((h.x0, h.y0, h.x1, h.y1), (722.0, 50.0, 742.0, 150.0));
        // Back on the PDF as printed: the inverse of where it is drawn.
        assert_eq!(turned.pdf_point(732.0, 100.0), Some((100.0, 110.0)));
        // Upside down, with 100 pt inserted near the top of the turned page.
        let half = SheetSpec { height: 942.0, gaps: vec![(10.0, 100.0)], turns: 2, ..turned.clone() };
        let half = SheetSpec { width: 595.0, ..half };
        let h = &pdf_hits(&w, &lines, &half)[0];
        assert_eq!((h.x0, h.x1), (445.0, 545.0));
        assert_eq!((h.y0, h.y1), (722.0 + 100.0, 742.0 + 100.0), "below the inserted space");
        // Upright: as before.
        let upright = SheetSpec { turns: 0, ..SheetSpec::a4(Background::Blank) };
        let h = &pdf_hits(&w, &lines, &upright)[0];
        assert_eq!((h.x0, h.y0), (50.0, 100.0));
    }

    fn marked<'a>(text: &'a str, query: &str) -> Vec<&'a str> {
        emphasis(text, &words(query)).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn marks_the_query_words_like_the_search_matches_them() {
        assert_eq!(marked("Übung zur Konvergenz", "uebung"), vec!["Übung"]);
        assert_eq!(marked("Grenzwert der Folge, Grenzwerte", "grenzwert"), vec!["Grenzwert", "Grenzwert"]);
        assert_eq!(marked("Satz 3: Grenzwert-Sätze", "sätze grenzwert"), vec!["Grenzwert", "Sätze"]);
        assert_eq!(marked("STRASSE", "straße"), vec!["STRASSE"]);
        // Overlapping words merge into one mark; nothing found, nothing marked.
        assert_eq!(marked("Konvergenz", "konv vergenz"), vec!["Konvergenz"]);
        assert!(marked("Integral", "grenzwert").is_empty());
    }

    #[test]
    fn long_lines_are_cut_around_the_first_mark() {
        let line = "Am Anfang steht ein langer Satz über vieles, dann endlich der Grenzwert der Folge und noch mehr Text danach bis zum Ende";
        let e = excerpt(line, &words("grenzwert"), 40);
        assert!(e.starts_with('…') && e.ends_with('…') && e.contains("Grenzwert"), "{e}");
        assert!(e.chars().count() <= 42);
        assert_eq!(excerpt("kurz", &words("x"), 40), "kurz");
    }

    #[test]
    fn the_library_search_finds_every_kind_and_reads_a_page_once() {
        use crate::ink::{Brush, InkPoint};
        use crate::notebook::{Background, Side, SheetSpec};
        use crate::sheet::IndexLine;
        let root = std::env::temp_dir().join(format!("n0te-libsearch-{}-{}", std::process::id(), crate::ids::new_id(5)));
        let lib = crate::store::Library::open(&root).unwrap();
        let nb = lib.create_notebook("Analysis").unwrap();
        let (main, page) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
        let (_, side) = nb.add_side_sheet(&main, Side::Right, 0, &SheetSpec::a4(Background::Text)).unwrap();
        let pdf = SheetSpec { pdf: Some(("b".repeat(64), 0)), ..SheetSpec::a4(Background::Blank) };
        let (_, scanned) = nb.add_sheet(None, 1, &pdf).unwrap();
        lib.save_notebook(&nb).unwrap();
        let s = lib.load_sheet(&nb.id(), &page).unwrap();
        let pts: Vec<InkPoint> = (0..10).map(|i| InkPoint { x: 50.0 + i as f32 * 5.0, y: 100.0, pressure: 0.5, t_ms: 0 }).collect();
        let st = s.add_stroke(Brush::default(), &pts).unwrap();
        s.set_index(&[IndexLine { key: "k".into(), text: "Der Grenzwert ist 2".into(), alts: vec![], strokes: vec![st], x0: 50.0, y0: 95.0, x1: 100.0, y1: 105.0 }], &[]).unwrap();
        lib.save_sheet(&nb.id(), &page, &s).unwrap();
        let t = lib.load_sheet(&nb.id(), &side).unwrap();
        t.set_page_text("# Notizen\nGrenzwerte von Folgen").unwrap();
        lib.save_sheet(&nb.id(), &side, &t).unwrap();
        // A scanned PDF page: no text layer, what OCR read is searched.
        let o = lib.load_sheet(&nb.id(), &scanned).unwrap();
        assert_eq!(o.pdf_ocr(), None, "never read");
        o.set_pdf_ocr(&[("Satz über Grenzwerte".into(), Rect::new(72.0, 300.0, 400.0, 320.0))]).unwrap();
        lib.save_sheet(&nb.id(), &scanned, &o).unwrap();
        assert!(!o.can_undo(), "undo leaves what OCR read alone");
        let mut cache = LibraryText::default();
        let mut asked = 0;
        let found = cache.search_notebook(&lib, &nb.id(), "grenzwert", &mut |_, _| { asked += 1; Vec::new() }).expect("found");
        assert_eq!(found.title, "Analysis");
        let kinds: Vec<(u32, i32, HitKind)> = found.pages.iter().map(|p| (p.number, p.side, p.kind)).collect();
        assert_eq!(kinds, vec![(1, 0, HitKind::Ink), (1, 1, HitKind::Text), (2, 0, HitKind::Pdf)]);
        assert_eq!(found.pages[0].snippet, "Der Grenzwert ist 2");
        assert_eq!(found.pages[2].rect[1], 300.0);
        assert!(cache.search_notebook(&lib, &nb.id(), "integral", &mut |_, _| Vec::new()).is_none());
        // The PDF page's text layer is asked once; a page read once isn't read again until it changes.
        cache.search_notebook(&lib, &nb.id(), "folgen", &mut |_, _| { asked += 1; Vec::new() });
        assert_eq!(asked, 1);
        assert_eq!(notebooks_by_recent(&lib), vec![nb.id()]);
        let _ = std::fs::remove_dir_all(root);
    }
}
