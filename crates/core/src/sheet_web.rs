//! A sheet's things from the web (pkg2 Q; see [`crate::websource`] and [`crate::linkcard`]):
//! the source an object keeps (key `"source"` in its map: pictures, quotes, link cards), link
//! cards (text boxes with key `"card"`), and a page's own source and text when it is made of a
//! web page (the sheet's map `"web"`: whole-page pages, live pages). Apps that predate them skip
//! the keys: they show the picture, the quote's text, the card's plain link.

use super::*;
use crate::linkcard::{self, CardInfo, CardLayout};
use crate::search::{HitKind, SearchText};
use crate::turn::{Pivot, Turned};
use crate::websource::{self, Source};

/// A link card on a page: its text box (top-left, width, font size as its scale, turn) and
/// what it shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub size: f32,
    pub angle: f32,
    pub info: CardInfo,
}

impl Card {
    /// Where its parts go ([`linkcard::layout`]).
    pub fn layout(&self) -> CardLayout {
        linkcard::layout(self.w, self.size, self.info.has_picture().then_some((self.info.pic_w, self.info.pic_h)))
    }

    /// Its box as it lies on the page (turned about its top-left corner, as text boxes are).
    pub fn turned(&self) -> Turned {
        Turned::new(self.x, self.y, self.w, self.layout().h, self.angle, Pivot::TopLeft)
    }

    /// A point of the card (from its top-left corner, upright) on the page.
    fn on_page(&self, lx: f32, ly: f32) -> (f32, f32) {
        let (s, c) = self.angle.sin_cos();
        (self.x + lx * c - ly * s, self.y + lx * s + ly * c)
    }
}

/// A thing from the web with the line under it: which object, its source, and whether it is a
/// picture (else a text box: a quote).
#[derive(Debug, Clone, PartialEq)]
pub struct SourceLine {
    pub id: String,
    pub source: Source,
    pub image: bool,
}

/// What an export draws of a page besides its ink: text boxes (cards as their words, the lines
/// under things from the web when they show), pictures (cards' too), strokes (cards' edges).
#[derive(Debug, Clone, Default)]
pub struct ExportParts {
    pub texts: Vec<TextBox>,
    pub images: Vec<ImageObj>,
    pub strokes: Vec<Stroke>,
}

/// The source line's font size (page points) and its gap below the thing.
pub const SOURCE_SIZE: f32 = 7.0;
pub const SOURCE_GAP: f32 = 3.0;

const WEB_MAP: &str = "web";
const SOURCE_KEY: &str = "source";
const CARD_KEY: &str = "card";
/// `false`: an object's source shows in the "Quellen" only, no line under it.
const NO_LINE_KEY: &str = "srcline";

impl Sheet {
    fn web_map(&self) -> LoroMap {
        self.doc.get_map(WEB_MAP)
    }

    fn object_map(&self, id: &str) -> Option<LoroMap> {
        match self.objects.get(id) {
            Some(ValueOrContainer::Container(Container::Map(m))) if id != WEB_SNAPSHOT_ID => Some(m),
            _ => None,
        }
    }

    /// A picture from the web onto the page, with its source: one step, as [`Sheet::add_image`].
    pub fn add_image_from(&self, blob: &str, x: f32, y: f32, w: f32, h: f32, src: &Source) -> Result<String> {
        if !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()) {
            return Err(Error::Invalid("image size must be positive".into()));
        }
        let id = ids::new_id(self.doc.peer_id());
        let m = self.objects.insert_container(&id, LoroMap::new())?;
        m.insert("kind", "image")?;
        m.insert("blob", blob)?;
        let z = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0);
        m.insert("z", z)?;
        for (k, v) in [("x", x), ("y", y), ("w", w), ("h", h)] {
            m.insert(k, v as f64)?;
        }
        m.insert(SOURCE_KEY, src.to_json())?;
        self.doc.commit();
        Ok(id)
    }

    /// A text box with `markdown` and a source (and a card; `line`: the line under it shows):
    /// one step.
    #[allow(clippy::too_many_arguments)]
    fn add_sourced_text(&self, x: f32, y: f32, w: f32, size: f32, markdown: &str, src: &Source, card: Option<&CardInfo>, line: bool) -> Result<String> {
        let id = ids::new_id(self.doc.peer_id());
        let m = self.objects.insert_container(&id, LoroMap::new())?;
        m.insert("kind", "text")?;
        m.insert("x", x as f64)?;
        m.insert("y", y as f64)?;
        m.insert("w", w.max(20.0) as f64)?;
        m.insert("size", size.clamp(4.0, 200.0) as f64)?;
        let t = m.insert_container("text", LoroText::new())?;
        t.insert(0, markdown)?;
        m.insert(SOURCE_KEY, src.to_json())?;
        if let Some(c) = card {
            m.insert(CARD_KEY, c.to_json())?;
        }
        if !line {
            m.insert(NO_LINE_KEY, false)?;
        }
        self.doc.commit();
        Ok(id)
    }

    /// A quote from a web page as a text box (`websource::quote_markdown`) with its source; Err
    /// when there is no text.
    pub fn add_quote(&self, x: f32, y: f32, w: f32, size: f32, quote: &str, src: &Source) -> Result<String> {
        let md = websource::quote_markdown(quote);
        if md.is_empty() {
            return Err(Error::Invalid("no text to quote".into()));
        }
        self.add_sourced_text(x, y, w, size, &md, src, None, true)
    }

    /// A quote from a web page at the end of a text page's body (a text page has no room for
    /// a text box): its quote lines and, under them as a paragraph of its own, where it came from
    /// ("— [Titel](Adresse) · 15.12.2026"; brackets and spaces in the address escaped so the link
    /// stays whole);
    /// Err when there is no text.
    pub fn quote_into_body(&self, quote: &str, src: &Source) -> Result<()> {
        let md = websource::quote_markdown(quote);
        if md.is_empty() {
            return Err(Error::Invalid("no text to quote".into()));
        }
        let title = if src.title.trim().is_empty() { crate::webshare::shown(&src.url) } else { src.title.trim().to_string() };
        let title: String = title.chars().map(|c| match c { '[' => '(', ']' => ')', '$' => '＄', c if c.is_control() => ' ', c => c }).collect();
        let url = src.url.replace('(', "%28").replace(')', "%29").replace(' ', "%20");
        let day = src.date_text();
        // Its own paragraph under the quote: links show as links there (not in quote lines).
        let line = if day.is_empty() { format!("— [{title}]({url})") } else { format!("— [{title}]({url}) · {day}") };
        let body = self.page_text();
        let body = body.trim_end();
        let sep = if body.is_empty() { "" } else { "\n\n" };
        self.set_page_text(&format!("{body}{sep}{md}\n\n{line}\n"))
    }

    /// A link as plain text (links as cards switched off) with its source, which shows in the
    /// "Quellen" but not as a line under it (the link says it already): one step.
    pub fn add_link_text(&self, x: f32, y: f32, w: f32, size: f32, text: &str, src: &Source) -> Result<String> {
        self.add_sourced_text(x, y, w, size, text, src, None, false)
    }

    /// A link card at (x, y), `w` wide at font size `size` ([`linkcard::WIDTH`], [`linkcard::SIZE`]
    /// as made): a text box with the plain link and the card beside it, its source the link.
    pub fn add_card(&self, x: f32, y: f32, w: f32, size: f32, card: &CardInfo, src: &Source) -> Result<String> {
        self.add_sourced_text(x, y, w, size, &card.markdown(), src, Some(card), false)
    }

    /// Object `id`'s source (None: none, or no such object).
    pub fn source_of(&self, id: &str) -> Option<Source> {
        map_str(&self.object_map(id)?, SOURCE_KEY).and_then(|s| Source::from_json(&s))
    }

    /// Every object with a source and that source (by id).
    pub fn sources(&self) -> Vec<(String, Source)> {
        let mut out = Vec::new();
        self.objects.for_each(|k, v| {
            if let ValueOrContainer::Container(Container::Map(m)) = v
                && k != WEB_SNAPSHOT_ID
                && let Some(s) = map_str(&m, SOURCE_KEY).and_then(|s| Source::from_json(&s))
            {
                out.push((k.to_string(), s));
            }
        });
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// The things with a line under them: pictures and text boxes (quotes) that have a source;
    /// cards say where they lead themselves.
    pub fn source_lines(&self) -> Vec<SourceLine> {
        let mut out = Vec::new();
        self.objects.for_each(|k, v| {
            if let ValueOrContainer::Container(Container::Map(m)) = v
                && k != WEB_SNAPSHOT_ID
                && map_str(&m, CARD_KEY).is_none()
                && map_bool(&m, NO_LINE_KEY) != Some(false)
                && let Some(kind) = map_str(&m, "kind").filter(|k| k == "image" || k == "text")
                && let Some(s) = map_str(&m, SOURCE_KEY).and_then(|s| Source::from_json(&s))
            {
                out.push(SourceLine { id: k.to_string(), source: s, image: kind == "image" });
            }
        });
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    /// The page's own source when it is made of a web page (whole-page pages, live pages).
    pub fn page_source(&self) -> Option<Source> {
        map_str(&self.web_map(), SOURCE_KEY).and_then(|s| Source::from_json(&s))
    }

    /// Sets the page's own source; the same again changes nothing (false). No step of the undo
    /// (as the web page's picture).
    pub fn set_page_source(&self, s: &Source) -> Result<bool> {
        let json = s.to_json();
        let m = self.web_map();
        if map_str(&m, SOURCE_KEY).as_deref() == Some(json.as_str()) {
            return Ok(false);
        }
        m.insert(SOURCE_KEY, json)?;
        self.doc.set_next_commit_origin(WEB_ORIGIN);
        self.doc.commit();
        Ok(true)
    }

    /// The text the page showed when it was made of a web page: lines with where they are (page
    /// points), searched like a PDF's text.
    pub fn web_lines(&self) -> Vec<(String, Rect)> {
        let lines = map_str(&self.web_map(), "lines").unwrap_or_default();
        lines
            .split(SEP_ITEM)
            .filter_map(|l| {
                let (text, r) = l.split_once(SEP_FIELD)?;
                let v: Vec<f32> = r.split(',').filter_map(|n| n.parse().ok()).collect();
                (v.len() == 4 && v.iter().all(|n| n.is_finite()) && !text.trim().is_empty()).then(|| (text.to_string(), Rect::new(v[0], v[1], v[2], v[3])))
            })
            .collect()
    }

    /// Keeps `lines` as the page's text (at most [`websource::LINES_MAX`]); the same again changes
    /// nothing (false). No step of the undo.
    pub fn set_web_lines(&self, lines: &[(String, Rect)]) -> Result<bool> {
        let clean = |t: &str| t.replace([SEP_FIELD, SEP_ITEM], " ");
        let text: Vec<String> = lines
            .iter()
            .filter(|(t, r)| !t.trim().is_empty() && [r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite()))
            .take(websource::LINES_MAX)
            .map(|(t, r)| format!("{}{SEP_FIELD}{},{},{},{}", clean(t), r.x0, r.y0, r.x1, r.y1))
            .collect();
        let joined = text.join(&SEP_ITEM.to_string());
        let m = self.web_map();
        if map_str(&m, "lines").unwrap_or_default() == joined {
            return Ok(false);
        }
        m.insert("lines", joined)?;
        self.doc.set_next_commit_origin(WEB_ORIGIN);
        self.doc.commit();
        Ok(true)
    }

    /// The page's link cards, bottom to top as text boxes lie (top to bottom).
    pub fn cards(&self) -> Vec<Card> {
        let mut out = Vec::new();
        self.objects.for_each(|k, v| {
            if let ValueOrContainer::Container(Container::Map(m)) = v
                && map_str(&m, "kind").as_deref() == Some("text")
                && let Some(info) = map_str(&m, CARD_KEY).and_then(|c| CardInfo::from_json(&c))
            {
                let f = |key: &str, d: f64| map_f64(&m, key).unwrap_or(d) as f32;
                out.push(Card { id: k.to_string(), x: f("x", 0.0), y: f("y", 0.0), w: f("w", linkcard::WIDTH as f64), size: f("size", linkcard::SIZE as f64), angle: crate::turn::norm(f("angle", 0.0)), info });
            }
        });
        out.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        out
    }

    /// The card `id` (None: no card).
    pub fn card(&self, id: &str) -> Option<Card> {
        let m = self.text_map(id)?;
        map_str(&m, CARD_KEY)?;
        self.cards().into_iter().find(|c| c.id == id)
    }

    /// Whether text box `id` is a link card.
    pub fn is_card(&self, id: &str) -> bool {
        self.text_map(id).is_some_and(|m| map_str(&m, CARD_KEY).is_some())
    }

    /// How tall text box `t` is: a card as its layout says, other boxes as [`TextBox::height`]
    /// guesses.
    pub fn box_height(&self, t: &TextBox) -> f32 {
        match self.text_map(&t.id).and_then(|m| map_str(&m, CARD_KEY)).and_then(|c| CardInfo::from_json(&c)) {
            Some(info) => linkcard::layout(t.w, t.size, info.has_picture().then_some((info.pic_w, info.pic_h))).h,
            None => text_box_height(t),
        }
    }

    /// Every blob the page shows: its pictures, the web page's picture, cards' pictures (what
    /// sync and bundles carry).
    pub fn blobs(&self) -> Vec<String> {
        let mut out: Vec<String> = self.images_with_web().into_iter().map(|i| i.blob).collect();
        out.extend(self.cards().into_iter().filter(|c| c.info.has_picture()).map(|c| c.info.blob));
        out.sort();
        out.dedup();
        out
    }

    /// What a search looks at besides the rest ([`Sheet::search_texts`]): the text the page
    /// showed as a web page, cards' titles, descriptions and sites.
    pub(super) fn web_search_texts(&self) -> Vec<SearchText> {
        let mut out: Vec<SearchText> = self.web_lines().into_iter().map(|(text, r)| SearchText { kind: HitKind::Web, text, alts: Vec::new(), strokes: Vec::new(), x0: r.x0, y0: r.y0, x1: r.x1, y1: r.y1 }).collect();
        for c in self.cards() {
            let b = c.turned().bounds();
            let text = [c.info.shown_title(), c.info.description.clone(), c.info.site.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
            out.push(SearchText { kind: HitKind::Web, text, alts: Vec::new(), strokes: Vec::new(), x0: b.x0, y0: b.y0, x1: b.x1, y1: b.y1 });
        }
        out
    }

    /// Where the line under `l`'s thing goes (page points; its top-left and width): under the
    /// thing as it lies, as wide as it (at least a little wider for a short line). `text_h`:
    /// the text box's height as the app drew it (None: as guessed).
    pub fn source_line_at(&self, l: &SourceLine, text_h: Option<f32>) -> Option<(f32, f32, f32)> {
        let b = if l.image {
            self.images().into_iter().find(|i| i.id == l.id)?.turned().bounds()
        } else {
            let t = self.text_boxes().into_iter().find(|t| t.id == l.id)?;
            t.turned(text_h.unwrap_or_else(|| self.box_height(&t))).bounds()
        };
        Some((b.x0, b.y1 + SOURCE_GAP, b.width().max(160.0)))
    }

    /// What an export draws of the page besides its ink ([`ExportParts`]): its text boxes (the
    /// body of a text page too; a card as its words), pictures (the web page's, then the
    /// page's, then cards'), cards' edges; with `sources` the lines under things from the web
    /// (the whole address, so PDF viewers make it a link).
    pub fn export_parts(&self, page_width: f32, sources: bool) -> ExportParts {
        let cards = self.cards();
        let mut texts: Vec<TextBox> = self.text_boxes_with_body(page_width).into_iter().filter(|t| !cards.iter().any(|c| c.id == t.id)).collect();
        let mut images = self.images_with_web();
        let mut strokes = Vec::new();
        for c in &cards {
            let l = c.layout();
            let k = c.size / linkcard::SIZE;
            if let Some(p) = l.pic {
                let (cx, cy) = c.on_page((p.x0 + p.x1) / 2.0, (p.y0 + p.y1) / 2.0);
                images.push(ImageObj { id: c.id.clone(), blob: c.info.blob.clone(), x: cx - p.width() / 2.0, y: cy - p.height() / 2.0, w: p.width(), h: p.height(), angle: c.angle });
            }
            let t = l.text;
            let mut y = t.y0;
            let mut part = |text: String, size: f32, lines: usize, y: &mut f32| {
                if text.is_empty() {
                    return;
                }
                let fitted = linkcard::fit(&text, t.width(), size, lines);
                let (px, py) = c.on_page(t.x0, *y);
                texts.push(TextBox { id: format!("{}:{}", c.id, texts.len()), x: px, y: py, w: t.width(), size, text: fitted, angle: c.angle });
                *y += size * linkcard::LEADING * lines as f32 + 3.0 * k;
            };
            part(c.info.site.clone(), l.site_size, 1, &mut y);
            part(format!("**{}**", c.info.shown_title().replace('*', "")), l.title_size, linkcard::TITLE_LINES, &mut y);
            part(c.info.description.clone(), l.desc_size, linkcard::DESC_LINES, &mut y);
            // The edge: a thin grey line round its rounded box.
            let r = l.radius;
            let mut pts: Vec<InkPoint> = Vec::new();
            let corners = [(l.w - r, r, -90.0f32), (l.w - r, l.h - r, 0.0), (r, l.h - r, 90.0), (r, r, 180.0)];
            for (cx, cy, from) in corners {
                for i in 0..=6 {
                    let a = (from + 15.0 * i as f32).to_radians();
                    let (x, y) = c.on_page(cx + r * a.cos(), cy + r * a.sin());
                    pts.push(InkPoint { x, y, pressure: 0.5, t_ms: 0 });
                }
            }
            if let Some(first) = pts.first().copied() {
                pts.push(first);
            }
            let brush = Brush { width: 0.8 * k, thinning: 0.0, color: 0xFFC9CDD4, kind: ink::KIND_PEN };
            strokes.push(Stroke { id: String::new(), bounds: bounds_of(&pts, brush.width), brush, points: pts });
        }
        if sources {
            for l in self.source_lines() {
                if let Some((x, y, w)) = self.source_line_at(&l, None) {
                    texts.push(TextBox { id: format!("{}:source", l.id), x, y, w, size: SOURCE_SIZE, text: l.source.print_line().replace(['*', '`', '$'], ""), angle: 0.0 });
                }
            }
        }
        ExportParts { texts, images, strokes }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quote_goes_to_the_end_of_a_text_pages_body_with_its_source() {
        let sheet = Sheet::create(1).unwrap();
        sheet.set_page_text("# Notizen\n\nErster Absatz.\n\n").unwrap();
        let src = Source { title: "Rust [Sprache]".into(), url: "https://de.wikipedia.org/wiki/Rust_(Programmiersprache)".into(), at: 0, day: "2026-12-16".into() };
        sheet.quote_into_body("Rust ist eine\nSprache für $5", &src).unwrap();
        let body = sheet.page_text();
        assert!(body.starts_with("# Notizen\n\nErster Absatz.\n\n> "), "{body}");
        assert!(body.contains("＄5"), "no formula from a dollar: {body}");
        assert!(body.contains("\n\n— [Rust (Sprache)](https://de.wikipedia.org/wiki/Rust_%28Programmiersprache%29)"), "the source as its own paragraph: {body}");
        assert!(body.ends_with('\n'));
        assert!(sheet.quote_into_body("  \n ", &src).is_err(), "nothing to quote");
    }

    fn src(url: &str) -> Source {
        Source::new("Seite", url, 1_765_800_000, "2026-12-15 10:00").unwrap()
    }

    #[test]
    fn things_from_the_web_keep_their_source_and_older_apps_see_them_plainly() {
        let s = Sheet::create(1).unwrap();
        let img = s.add_image_from("blob", 10.0, 20.0, 100.0, 50.0, &src("https://a.de/bild")).unwrap();
        let q = s.add_quote(10.0, 100.0, 200.0, 12.0, "Ein Satz.", &src("https://b.de/")).unwrap();
        let plain = s.add_text_box(0.0, 300.0, 100.0, 12.0, "selbst getippt").unwrap();
        let link = s.add_link_text(0.0, 400.0, 100.0, 12.0, "Seite\nhttps://c.de/", &src("https://c.de/")).unwrap();
        assert!(s.source_lines().iter().all(|l| l.id != link), "a plain link has no line under it");
        assert!(s.undo().unwrap());
        assert!(s.add_quote(0.0, 0.0, 100.0, 12.0, "  ", &src("https://b.de/")).is_err());
        assert_eq!(s.source_of(&img).unwrap().url, "https://a.de/bild");
        assert_eq!(s.source_of(&plain), None);
        assert_eq!(s.sources().len(), 2);
        let lines = s.source_lines();
        assert_eq!(lines.iter().map(|l| (l.id.as_str(), l.image)).collect::<Vec<_>>().len(), 2);
        assert!(lines.iter().any(|l| l.id == img && l.image) && lines.iter().any(|l| l.id == q && !l.image));
        // A picture and a text box as any other (what apps before sources see).
        assert_eq!(s.images().len(), 1);
        assert_eq!(s.text_boxes().iter().find(|t| t.id == q).unwrap().text, "> „Ein Satz.“");
        assert_eq!(s.search("ein satz", 595.0).len(), 1, "a quote is found as text");
        // One step each: undo takes the quote with its source.
        assert!(s.undo().unwrap());
        assert!(s.undo().unwrap());
        assert!(s.source_of(&q).is_none() && s.text_boxes().is_empty());
        // The line goes under the picture.
        let l = s.source_lines().into_iter().find(|l| l.id == img).unwrap();
        assert_eq!(s.source_line_at(&l, None), Some((10.0, 73.0, 160.0)));
        // It survives a copy to another sheet and a reload.
        let other = Sheet::create(2).unwrap();
        s.copy_objects_into(std::slice::from_ref(&img), &other, 0.0, 0.0).unwrap();
        let back = Sheet::load(3, &other.snapshot().unwrap()).unwrap();
        assert_eq!(back.source_of(&img).unwrap().title, "Seite");
    }

    #[test]
    fn a_page_made_of_a_web_page_keeps_its_source_and_text_out_of_the_undo() {
        let s = Sheet::create(1).unwrap();
        assert!(s.page_source().is_none() && s.web_lines().is_empty());
        assert!(s.set_page_source(&src("https://a.de/")).unwrap());
        assert!(!s.set_page_source(&src("https://a.de/")).unwrap(), "the same again: nothing");
        let lines = vec![("Satz des Pythagoras".to_string(), Rect::new(10.0, 20.0, 200.0, 32.0)), (format!("mit{SEP_ITEM}Trenner"), Rect::new(0.0, 40.0, 50.0, 50.0)), ("  ".into(), Rect::new(0.0, 0.0, 1.0, 1.0))];
        assert!(s.set_web_lines(&lines).unwrap());
        assert!(!s.set_web_lines(&lines).unwrap());
        let got = s.web_lines();
        assert_eq!(got.len(), 2);
        assert_eq!(got[1].0, "mit Trenner");
        assert!(!s.can_undo(), "no step of the undo");
        // The notebook's search finds it, as web text.
        let hits = s.search("pythagoras", 595.0);
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].kind, hits[0].y0), (HitKind::Web, 20.0));
        assert_eq!(Sheet::load(2, &s.snapshot().unwrap()).unwrap().page_source().unwrap().url, "https://a.de/");
    }

    #[test]
    fn a_link_card_is_a_text_box_with_a_card_that_lays_out_and_moves_as_one() {
        let s = Sheet::create(1).unwrap();
        let info = CardInfo { url: "https://a.de/p".into(), title: "Pythagoras".into(), description: "Dreiecke und mehr".into(), site: "Mathebuch".into(), blob: "ab".repeat(32), pic_w: 800, pic_h: 400 };
        let id = s.add_card(50.0, 60.0, linkcard::WIDTH, linkcard::SIZE, &info, &src("https://a.de/p")).unwrap();
        let tb = s.text_boxes().into_iter().find(|t| t.id == id).unwrap();
        assert_eq!(tb.text, "[Pythagoras](https://a.de/p)", "what older apps show");
        assert!(s.is_card(&id));
        let c = s.card(&id).unwrap();
        assert_eq!(c.info, info);
        let h = c.layout().h;
        assert_eq!(s.box_height(&tb), h);
        assert_eq!(s.bounds_of(std::slice::from_ref(&id)), Rect::new(50.0, 60.0, 50.0 + linkcard::WIDTH, 60.0 + h));
        assert_eq!(s.blobs(), vec!["ab".repeat(32)]);
        assert!(s.source_lines().is_empty(), "a card says where it leads itself");
        // The lasso takes it by its middle (as tall as the card).
        let poly = [40.0, 60.0 + h * 0.4, 400.0, 60.0 + h * 0.4, 400.0, 60.0 + h, 40.0, 60.0 + h];
        assert_eq!(s.lasso_objects(&poly), vec![id.clone()]);
        s.transform(std::slice::from_ref(&id), 10.0, 0.0, 2.0, 50.0, 60.0).unwrap();
        let c = s.card(&id).unwrap();
        assert_eq!((c.x, c.w, c.size), (60.0, linkcard::WIDTH * 2.0, linkcard::SIZE * 2.0));
        // Found by its description, once (not also as its plain link).
        let hits = s.search("dreiecke", 595.0);
        assert_eq!(hits.len(), 1);
        assert_eq!(s.search("pythagoras", 595.0).len(), 1);
    }

    #[test]
    fn the_export_draws_cards_and_shows_sources_only_when_asked() {
        let s = Sheet::create(1).unwrap();
        s.add_image_from("pic", 10.0, 20.0, 100.0, 50.0, &src("https://a.de/bild")).unwrap();
        let info = CardInfo { url: "https://a.de/p".into(), title: "Titel".into(), description: "Text".into(), site: "a.de".into(), blob: "cd".repeat(32), pic_w: 10, pic_h: 10 };
        s.add_card(0.0, 200.0, linkcard::WIDTH, linkcard::SIZE, &info, &src("https://a.de/p")).unwrap();
        let without = s.export_parts(595.0, false);
        assert_eq!(without.images.len(), 2, "the picture and the card's");
        assert_eq!(without.strokes.len(), 1, "the card's edge");
        assert!(without.texts.iter().all(|t| !t.text.contains("](")), "no plain link in the export");
        assert!(without.texts.iter().any(|t| t.text == "**Titel**"));
        let with = s.export_parts(595.0, true);
        let line = with.texts.iter().find(|t| t.id.ends_with(":source")).unwrap();
        assert!(line.text.contains("https://a.de/bild") && line.y > 70.0, "{line:?}");
    }
}
