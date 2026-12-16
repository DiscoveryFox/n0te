//! Where things from the web came from (both apps, pkg2 Q): every picture, cut-out, quote, link
//! card and page that comes into a notebook from the browser keeps its [`Source`] — the page's
//! title, its address and the day it was taken. Objects keep it in their own map (key
//! `"source"`, see `Sheet::add_image_from`), pages made of a web page ("Ganze Seite als Seiten",
//! live pages) in the sheet (`Sheet::page_source`). Apps that predate it ignore it; it is kept
//! whether the line under the thing shows or not (Einstellungen › Browser › "Quelle unter
//! Eingefügtem zeigen"), so switching it on later shows it.
//!
//! "Quellen" of a notebook ([`notebook_sources`]): every source in it, the same page once (the
//! newest), newest first, with the pages it is on — as plain text ([`sources_text`]) or as a
//! tidy text page at the end ([`add_sources_page`]).
//!
//! The text of what came from the web, for the notebook's search ([`TEXT_JS`], [`lines_on_pages`],
//! [`lines_in_view`]): the lines a page shows with where they are, kept with the page
//! (`Sheet::set_web_lines`) and searched like the text of a PDF.

use crate::ink::Rect;
use crate::notebook::{Background, Notebook, OutlineRow, SheetSpec};
use crate::store::Library;
use crate::webshare::{is_web, shown, shown_full};
use crate::Result;

/// The longest title kept (characters).
pub const TITLE_MAX: usize = 300;
/// The longest address kept (bytes).
pub const URL_MAX: usize = 2048;
/// The longest quote taken from a page (characters).
pub const QUOTE_MAX: usize = 5000;

/// Where something came from: the page's title ("" when it had none), its address (a web
/// address), when (unix seconds) and that day in local time ("YYYY-MM-DD"; "" when unknown).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub title: String,
    pub url: String,
    pub at: u64,
    pub day: String,
}

impl Source {
    /// A source for `url` (None unless it is a web address), taken at `at` (unix seconds);
    /// `local` is that moment in local time, "YYYY-MM-DD HH:MM" (`n0te_platform::local_time`)
    /// or "YYYY-MM-DD" (else the UTC day). Title and address are cleaned and cut to size.
    pub fn new(title: &str, url: &str, at: u64, local: &str) -> Option<Source> {
        let url = clean_url(url)?;
        let title = clean_title(title, &url);
        let day = day_of(local).unwrap_or_else(|| utc_day(at));
        Some(Source { title, url, at, day })
    }

    /// As stored with an object or a page (JSON).
    pub fn to_json(&self) -> String {
        serde_json::json!({ "t": self.title, "u": self.url, "at": self.at, "d": self.day }).to_string()
    }

    /// From what [`Source::to_json`] wrote (any device's: checked and cleaned again); None when
    /// it isn't one.
    pub fn from_json(s: &str) -> Option<Source> {
        if s.len() > 8 * 1024 {
            return None;
        }
        let v: serde_json::Value = serde_json::from_str(s).ok()?;
        let url = clean_url(v.get("u")?.as_str()?)?;
        let title = clean_title(v.get("t").and_then(|t| t.as_str()).unwrap_or(""), &url);
        let at = v.get("at").and_then(|a| a.as_u64()).unwrap_or(0);
        let day = v.get("d").and_then(|d| d.as_str()).and_then(day_of).unwrap_or_default();
        Some(Source { title, url, at, day })
    }

    /// The day as people write it here: "15.12.2026" ("" when unknown).
    pub fn date_text(&self) -> String {
        let p: Vec<&str> = self.day.split('-').collect();
        match p.as_slice() {
            [y, m, d] => format!("{d}.{m}.{y}"),
            _ => String::new(),
        }
    }

    /// The line under the thing: "Titel · host · 15.12.2026" (the title cut short).
    pub fn line(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.title.is_empty() {
            parts.push(cut(&self.title, 80));
        }
        parts.push(shown(&self.url));
        let d = self.date_text();
        if !d.is_empty() {
            parts.push(d);
        }
        parts.join(" · ")
    }

    /// The line as printed (PDF export): the whole address, so PDF viewers make it a link.
    pub fn print_line(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.title.is_empty() {
            parts.push(cut(&self.title, 80));
        }
        parts.push(self.url.clone());
        let d = self.date_text();
        if !d.is_empty() {
            parts.push(d);
        }
        parts.join(" · ")
    }

    /// As a reference: "Titel. https://… (abgerufen am 15.12.2026)".
    pub fn cite(&self) -> String {
        let mut s = String::new();
        if !self.title.is_empty() {
            s.push_str(&self.title);
            if !self.title.ends_with(['.', '!', '?']) {
                s.push('.');
            }
            s.push(' ');
        }
        s.push_str(&self.url);
        let d = self.date_text();
        if !d.is_empty() {
            s.push_str(&format!(" (abgerufen am {d})"));
        }
        s
    }
}

/// A web address as kept: trimmed, web only, no spaces or control characters, not too long.
pub fn clean_url(url: &str) -> Option<String> {
    let u = url.trim();
    (is_web(u) && u.len() <= URL_MAX && !u.chars().any(|c| c.is_whitespace() || c.is_control())).then(|| u.to_string())
}

/// A title as kept: one line, no control characters, at most [`TITLE_MAX`] characters; "" when
/// it is only the address again.
pub fn clean_title(title: &str, url: &str) -> String {
    let one: String = title.chars().map(|c| if c.is_control() || c.is_whitespace() { ' ' } else { c }).collect();
    let t = one.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let t: String = t.chars().take(TITLE_MAX).collect();
    if t == url.trim() { String::new() } else { t }
}

/// At most `max` characters of `s`, "…" at the end when it was longer.
pub fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let t: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", t.trim_end())
}

/// "YYYY-MM-DD" from "YYYY-MM-DD…" (None if it doesn't start like a date).
fn day_of(local: &str) -> Option<String> {
    let d = local.trim().get(..10)?;
    let b = d.as_bytes();
    let ok = b.len() == 10 && b[4] == b'-' && b[7] == b'-' && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
    ok.then(|| d.to_string())
}

/// The UTC day of unix seconds `at` ("" for 0: unknown).
fn utc_day(at: u64) -> String {
    if at == 0 {
        return String::new();
    }
    // Days since 1970-01-01 → date (H. Hinnant's algorithm).
    let z = (at / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// What decides that two addresses are the same page: the host's case, a "www.", the part after
/// "#" and a "/" at the end don't matter.
pub fn same_page_key(url: &str) -> String {
    let u = url.trim();
    let u = u.split('#').next().unwrap_or(u);
    let (scheme, rest) = u.split_once("://").unwrap_or(("", u));
    let (host, path) = rest.find(['/', '?']).map_or((rest, ""), |i| (&rest[..i], &rest[i..]));
    let host = host.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let path = path.strip_suffix('/').unwrap_or(path);
    let scheme = if scheme.eq_ignore_ascii_case("http") { "https" } else { scheme };
    format!("{}://{host}{path}", scheme.to_ascii_lowercase())
}

// --- a quote -------------------------------------------------------------------------------------

/// A quote from a page as a text box's Markdown: each paragraph a quote line ("> "), the whole
/// in „…“, at most [`QUOTE_MAX`] characters (cut at a word, "…"); "" when there is no text.
/// `$` becomes "＄" (two of them would make a formula).
pub fn quote_markdown(text: &str) -> String {
    let clean: String = text.replace("\r\n", "\n").replace('\r', "\n").chars().map(|c| if c == '\n' { c } else if c.is_control() || c.is_whitespace() { ' ' } else { c }).collect();
    let paras: Vec<String> = clean.split('\n').map(|l| l.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect();
    let mut all = paras.join("\n");
    if all.is_empty() {
        return String::new();
    }
    if all.chars().count() > QUOTE_MAX {
        let mut t: String = all.chars().take(QUOTE_MAX).collect();
        if let Some(i) = t.rfind([' ', '\n']).filter(|&i| i > QUOTE_MAX / 2) {
            t.truncate(i);
        }
        all = format!("{}…", t.trim_end());
    }
    let all = all.replace('$', "＄");
    let lines: Vec<&str> = all.split('\n').collect();
    let n = lines.len();
    lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let open = if i == 0 { "„" } else { "" };
            let close = if i + 1 == n { "“" } else { "" };
            format!("> {open}{l}{close}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// --- "Quellen" of a notebook -----------------------------------------------------------------------

/// One source in a notebook's list: the page (newest time it was taken, its newest title) and
/// the notebook's pages it is on (numbers as the outline counts them, side pages their main
/// page's).
#[derive(Debug, Clone, PartialEq)]
pub struct Cited {
    pub source: Source,
    pub pages: Vec<u32>,
}

impl Cited {
    /// "S. 3" / "S. 3, 5, 8" ("" without pages).
    pub fn pages_text(&self) -> String {
        if self.pages.is_empty() {
            return String::new();
        }
        format!("S. {}", self.pages.iter().map(u32::to_string).collect::<Vec<_>>().join(", "))
    }
}

/// Sources with the page each is on, merged: the same page ([`same_page_key`]) once — its
/// newest time and the newest title it had — with all its pages; newest first.
pub fn merge(items: impl IntoIterator<Item = (Source, u32)>) -> Vec<Cited> {
    // Per page: the newest source, the newest title it had (and when), its pages.
    type Group = (String, Cited, Option<(u64, String)>);
    let mut by: Vec<Group> = Vec::new();
    for (s, page) in items {
        let key = same_page_key(&s.url);
        let titled = (!s.title.is_empty()).then(|| (s.at, s.title.clone()));
        match by.iter_mut().find(|(k, _, _)| *k == key) {
            Some((_, c, title)) => {
                if let Some(t) = titled
                    && title.as_ref().is_none_or(|(at, _)| t.0 >= *at)
                {
                    *title = Some(t);
                }
                if s.at > c.source.at {
                    c.source = s;
                }
                c.pages.push(page);
            }
            None => by.push((key, Cited { source: s, pages: vec![page] }, titled)),
        }
    }
    let mut out: Vec<Cited> = by
        .into_iter()
        .map(|(_, mut c, title)| {
            c.source.title = title.map(|t| t.1).unwrap_or_default();
            c.pages.retain(|&p| p > 0);
            c.pages.sort_unstable();
            c.pages.dedup();
            c
        })
        .collect();
    out.sort_by(|a, b| b.source.at.cmp(&a.source.at).then_with(|| a.source.title.cmp(&b.source.title)).then_with(|| a.source.url.cmp(&b.source.url)));
    out
}

/// Every source in notebook `nb` (id `notebook`), merged ([`merge`]): what was put on its pages
/// from the web, pages made of web pages, live pages (their address; title and day when known).
pub fn notebook_sources(lib: &Library, nb: &Notebook, notebook: &str) -> Vec<Cited> {
    let mut items: Vec<(Source, u32)> = Vec::new();
    let mut number = 0u32;
    for row in nb.outline(true) {
        let OutlineRow::Sheet { sheet_id, spec, left, right, .. } = row else { continue };
        number += 1;
        let sheets = std::iter::once((sheet_id, spec)).chain(left.into_iter().chain(right).map(|s| (s.sheet_id, s.spec)));
        for (id, spec) in sheets {
            let Ok(sheet) = lib.load_sheet(notebook, &id) else { continue };
            let page = sheet.page_source();
            // A live page from before sources: its address at least.
            let live = spec.web.as_deref().filter(|_| page.as_ref().is_none_or(|p| Some(p.url.as_str()) != spec.web.as_deref())).and_then(clean_url).map(|url| Source { title: String::new(), url, at: 0, day: String::new() });
            items.extend(page.into_iter().chain(live).chain(sheet.sources().into_iter().map(|(_, s)| s)).map(|s| (s, number)));
        }
    }
    merge(items)
}

/// The list as plain text: one source per line ([`Source::cite`]).
pub fn sources_text(list: &[Cited]) -> String {
    list.iter().map(|c| c.source.cite()).collect::<Vec<_>>().join("\n")
}

/// The list as a text page's Markdown: "# Quellen", then one numbered line per source — title,
/// the address as a link, when, the pages.
pub fn sources_markdown(list: &[Cited]) -> String {
    let mut out = String::from("# Quellen\n");
    for (i, c) in list.iter().enumerate() {
        let s = &c.source;
        // Brackets in a title would end the link's text early: the title stays outside it.
        let mut line = format!("{}. ", i + 1);
        if !s.title.is_empty() {
            line.push_str(&format!("{} — ", s.title.replace(['[', ']'], "")));
        }
        line.push_str(&format!("[{}]({})", shown_full(&s.url).replace(['[', ']'], ""), s.url.replace([')', '('], "")));
        let d = s.date_text();
        if !d.is_empty() {
            line.push_str(&format!(" · abgerufen am {d}"));
        }
        let p = c.pages_text();
        if !p.is_empty() {
            line.push_str(&format!(" · {p}"));
        }
        out.push('\n');
        out.push_str(&line);
    }
    out
}

/// "Als Seite einfügen": the list as a new text page "Quellen" at the end of notebook `nb` (one
/// step of the page undo); the page's document is saved, the notebook is the caller's to save.
/// Returns the new page's (node, sheet id).
pub fn add_sources_page(lib: &Library, nb: &Notebook, notebook: &str, list: &[Cited]) -> Result<(String, String)> {
    let (parent, index) = crate::import::position(&nb.outline(true), &crate::import::Place::End);
    let made = nb.undoable(|nb| nb.add_sheet(parent.as_deref(), index, &SheetSpec::a4(Background::Text)))?;
    let sheet = lib.load_sheet(notebook, &made.1)?;
    sheet.set_page_text(&sources_markdown(list))?;
    lib.save_sheet(notebook, &made.1, &sheet)?;
    Ok(made)
}

// --- the text of a web page, for the search ----------------------------------------------------------

/// The lines of text a page shows, with where they are (CSS px): `[[text, x, y, w, h], …]` as
/// JSON. With `view` true only what shows now, in the view's coordinates; else the whole page,
/// in the document's (y counted from its top). Words are put together into lines by where they
/// stand; at most 6000 lines, 300 000 characters; hidden text and scripts left out.
pub const TEXT_JS: &str = r#"(function(view){
var d=document,w=window,out=[],chars=0,sy=view?0:w.scrollY,sx=view?0:w.scrollX,vh=w.innerHeight,vw=w.innerWidth;
var tw=d.createTreeWalker(d.body||d.documentElement,NodeFilter.SHOW_TEXT,{acceptNode:function(n){var p=n.parentElement;if(!p||/^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|SVG|CANVAS)$/i.test(p.tagName)||!n.data.trim()){return NodeFilter.FILTER_REJECT;}return NodeFilter.FILTER_ACCEPT;}});
var n,r=d.createRange();
while((n=tw.nextNode())&&out.length<6000&&chars<300000){
var p=n.parentElement,cs=getComputedStyle(p);if(cs.visibility==='hidden'||cs.display==='none'||parseFloat(cs.opacity)===0){continue;}
var t=n.data,re=/\S+/g,m,line=null;
while((m=re.exec(t))&&out.length<6000){r.setStart(n,m.index);r.setEnd(n,m.index+m[0].length);var b=r.getBoundingClientRect();if(b.width<1||b.height<1){continue;}
if(view&&(b.bottom<0||b.top>vh||b.right<0||b.left>vw)){continue;}
if(line&&Math.abs(b.top-line[5])<b.height*0.5&&b.left>=line[1]+line[3]-2-sx){line[0]+=' '+m[0];line[3]=Math.max(line[3],b.right+sx-line[1]);line[4]=Math.max(line[4],b.bottom+sy-line[2]);}
else{if(line){out.push(line.slice(0,5));chars+=line[0].length;}line=[m[0],b.left+sx,b.top+sy,b.width,b.height,b.top];}}
if(line){out.push(line.slice(0,5));chars+=line[0].length;}}
return JSON.stringify(out);})"#;

/// The call of [`TEXT_JS`]: what shows now (`view`) or the whole page.
pub fn text_script(view: bool) -> String {
    format!("{TEXT_JS}({view})")
}

/// A line of a web page's text where it stands (CSS px).
#[derive(Debug, Clone, PartialEq)]
pub struct WebLine {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// The longest line kept (characters).
const LINE_MAX: usize = 2000;
/// At most this many lines are kept for one page of the notebook.
pub const LINES_MAX: usize = 6000;

/// What [`TEXT_JS`] answered (untrusted: sizes and numbers checked); nothing when it isn't that.
pub fn parse_lines(json: &str) -> Vec<WebLine> {
    let s = json.trim();
    // WebView2 hands the answer back as a JSON string itself.
    let inner;
    let s = if s.starts_with('"') {
        inner = serde_json::from_str::<String>(s).unwrap_or_default();
        inner.as_str()
    } else {
        s
    };
    if s.len() > 8 * 1024 * 1024 {
        return Vec::new();
    }
    let Ok(v) = serde_json::from_str::<Vec<serde_json::Value>>(s) else { return Vec::new() };
    v.iter()
        .take(LINES_MAX)
        .filter_map(|l| {
            let a = l.as_array()?;
            let text: String = a.first()?.as_str()?.chars().filter(|c| !c.is_control()).take(LINE_MAX).collect();
            let n = |i: usize| a.get(i).and_then(|x| x.as_f64()).map(|x| x as f32).filter(|x| x.is_finite() && x.abs() < 1e7);
            let line = WebLine { text: text.trim().to_string(), x: n(1)?, y: n(2)?, w: n(3)?.max(0.0), h: n(4)?.max(0.0) };
            (!line.text.is_empty()).then_some(line)
        })
        .collect()
}

/// The lines of a whole web page on the pages it became ("Ganze Seite als Seiten",
/// `webnotes::plan`): `px_per_css` picture px per CSS px of the page; per page of the plan its
/// lines in page points (a line goes to the page its middle is on).
pub fn lines_on_pages(lines: &[WebLine], plan: &crate::webnotes::Plan, px_per_css: f32) -> Vec<Vec<(String, Rect)>> {
    let mut out: Vec<Vec<(String, Rect)>> = vec![Vec::new(); plan.pages.len()];
    if !(px_per_css.is_finite() && px_per_css > 0.0) {
        return out;
    }
    for l in lines {
        let mid = (l.y + l.h / 2.0) * px_per_css;
        if mid < 0.0 {
            continue;
        }
        let at = plan.pages.iter().enumerate().find_map(|(i, p)| p.tiles.iter().find(|t| mid >= t.src_y as f32 && mid < (t.src_y + t.src_h) as f32).map(|t| (i, t)));
        let Some((i, t)) = at else { continue };
        if out[i].len() >= LINES_MAX {
            continue;
        }
        // Picture px → page points on this tile.
        let k = t.h / t.src_h.max(1) as f32;
        let (x0, x1) = (t.x + l.x * px_per_css * k, t.x + (l.x + l.w) * px_per_css * k);
        let (y0, y1) = (t.y + (l.y * px_per_css - t.src_y as f32) * k, t.y + ((l.y + l.h) * px_per_css - t.src_y as f32) * k);
        let (x0, y0, x1, y1) = (x0.max(t.x), y0.max(t.y), x1.min(t.x + t.w), y1.min(t.y + t.h));
        if x1 > x0 && y1 > y0 {
            out[i].push((l.text.clone(), Rect::new(x0, y0, x1, y1)));
        }
    }
    out
}

/// The lines a live page shows (its view `view_w` CSS px wide, [`TEXT_JS`] with `view`) in page
/// points of a page `page_w` × `page_h` points.
pub fn lines_in_view(lines: &[WebLine], view_w: f32, page_w: f32, page_h: f32) -> Vec<(String, Rect)> {
    if !(view_w > 0.0 && page_w > 0.0 && view_w.is_finite() && page_w.is_finite()) {
        return Vec::new();
    }
    let k = page_w / view_w;
    lines
        .iter()
        .filter_map(|l| {
            let (x0, y0, x1, y1) = ((l.x * k).max(0.0), (l.y * k).max(0.0), ((l.x + l.w) * k).min(page_w), ((l.y + l.h) * k).min(page_h));
            (x1 > x0 && y1 > y0).then(|| (l.text.clone(), Rect::new(x0, y0, x1, y1)))
        })
        .take(LINES_MAX)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src(title: &str, url: &str, at: u64) -> Source {
        Source::new(title, url, at, "2026-12-15 10:00").unwrap()
    }

    #[test]
    fn a_source_is_a_web_address_with_a_clean_title_and_its_day() {
        let s = Source::new("  Der\n Satz\t des Pythagoras ", " https://de.wikipedia.org/wiki/Satz_des_Pythagoras ", 1_765_800_000, "2026-12-15 23:30").unwrap();
        assert_eq!(s.title, "Der Satz des Pythagoras");
        assert_eq!(s.url, "https://de.wikipedia.org/wiki/Satz_des_Pythagoras");
        assert_eq!(s.date_text(), "15.12.2026");
        assert_eq!(s.line(), "Der Satz des Pythagoras · de.wikipedia.org · 15.12.2026");
        assert_eq!(s.print_line(), "Der Satz des Pythagoras · https://de.wikipedia.org/wiki/Satz_des_Pythagoras · 15.12.2026");
        assert_eq!(s.cite(), "Der Satz des Pythagoras. https://de.wikipedia.org/wiki/Satz_des_Pythagoras (abgerufen am 15.12.2026)");
        assert!(Source::new("x", "javascript:alert(1)", 0, "").is_none());
        assert!(Source::new("x", "file:///etc/passwd", 0, "").is_none());
        assert!(Source::new("x", "https://a.de/a b", 0, "").is_none(), "no spaces in an address");
        assert!(Source::new("x", &format!("https://a.de/{}", "x".repeat(URL_MAX)), 0, "").is_none());
        // The title that is only the address is no title; the UTC day without a local one.
        let s = Source::new("https://a.de/", "https://a.de/", 86_400 * 20_437 + 3600, "?").unwrap();
        assert_eq!((s.title.as_str(), s.day.as_str()), ("", "2025-12-15"));
        assert_eq!(s.line(), "a.de · 15.12.2025");
        assert_eq!(s.cite(), "https://a.de/ (abgerufen am 15.12.2025)");
        let long = Source::new(&"Wort ".repeat(200), "https://a.de/", 0, "").unwrap();
        assert!(long.title.chars().count() <= TITLE_MAX && long.date_text().is_empty());
        assert!(long.line().chars().count() < 100, "the line keeps the title short");
    }

    #[test]
    fn sources_survive_as_json_and_hostile_json_is_refused() {
        let s = src("Titel „mit“ \"Zeichen\"", "https://a.de/x?y=1#z", 42);
        assert_eq!(Source::from_json(&s.to_json()), Some(s));
        assert_eq!(Source::from_json("{}"), None);
        assert_eq!(Source::from_json(r#"{"u":"javascript:x"}"#), None);
        assert_eq!(Source::from_json("nonsense"), None);
        assert_eq!(Source::from_json(&format!(r#"{{"u":"https://a.de","t":"{}"}}"#, "x".repeat(10_000))), None);
        // Another device's odd values: cleaned.
        let s = Source::from_json(r#"{"u":"https://a.de","t":"a\u0007b\nc","at":-5,"d":"bogus"}"#).unwrap();
        assert_eq!((s.title.as_str(), s.at, s.day.as_str()), ("a b c", 0, ""));
    }

    #[test]
    fn the_same_page_is_one_source_newest_first_with_its_pages() {
        let list = merge(vec![
            (src("Alt", "https://www.A.de/seite/", 10), 3),
            (src("", "http://a.de/seite#teil", 30), 7),
            (src("Andere", "https://b.de/", 20), 2),
            (src("Neu", "https://a.de/seite", 25), 3),
        ]);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].source.at, 30, "newest first");
        assert_eq!(list[0].source.title, "Neu", "the newest title it had");
        assert_eq!(list[0].pages, vec![3, 7]);
        assert_eq!(list[0].pages_text(), "S. 3, 7");
        assert_eq!(list[1].source.title, "Andere");
        let text = sources_text(&list);
        assert_eq!(text.lines().count(), 2);
        assert!(text.lines().next().unwrap().starts_with("Neu. http://a.de/seite#teil (abgerufen am 15.12.2026)"), "{text}");
        let md = sources_markdown(&list);
        assert!(md.starts_with("# Quellen\n\n1. Neu — [a.de/seite#teil](http://a.de/seite#teil) · abgerufen am 15.12.2026 · S. 3, 7\n2. Andere"), "{md}");
    }

    #[test]
    fn a_quote_is_quoted_cut_and_harmless() {
        assert_eq!(quote_markdown("  Ein  Satz.\r\n\r\nZweiter\tAbsatz. "), "> „Ein Satz.\n> Zweiter Absatz.“");
        assert_eq!(quote_markdown(" \n "), "");
        assert_eq!(quote_markdown("Kostet $5 statt $10"), "> „Kostet ＄5 statt ＄10“");
        let q = quote_markdown(&"Wort ".repeat(3000));
        assert!(q.chars().count() <= QUOTE_MAX + 10 && q.ends_with("…“"), "{}", &q[q.len() - 20..]);
    }

    #[test]
    fn web_lines_land_on_the_page_their_middle_is_on() {
        use crate::webnotes::{PagePlan, Plan, Tile};
        // Two pages, 100 picture px each, drawn 200 pt tall (2 pt per px), 2 px per CSS px.
        let plan = Plan { pages: vec![PagePlan { width: 400.0, height: 200.0, tiles: vec![Tile { src_y: 0, src_h: 100, x: 0.0, y: 0.0, w: 400.0, h: 200.0 }] }, PagePlan { width: 400.0, height: 200.0, tiles: vec![Tile { src_y: 100, src_h: 100, x: 0.0, y: 0.0, w: 400.0, h: 200.0 }] }], cut: false };
        let json = r#"[["Oben",10,5,40,10],["Unten",0,60,20,10],["Weg",0,500,10,10],[5,1,1,1,1],["Kaputt","x",1,1,1]]"#;
        let lines = parse_lines(json);
        assert_eq!(lines.len(), 3);
        let pages = lines_on_pages(&lines, &plan, 2.0);
        assert_eq!(pages[0], vec![("Oben".to_string(), Rect::new(40.0, 20.0, 200.0, 60.0))]);
        assert_eq!(pages[1].len(), 1);
        assert_eq!(pages[1][0].0, "Unten");
        assert_eq!(pages[1][0].1.y0, 40.0, "60 CSS px = row 120 = 20 rows into page 2 = 40 pt");
        // A string of JSON (WebView2) and nonsense.
        assert_eq!(parse_lines(&serde_json::to_string(json).unwrap()).len(), 3);
        assert!(parse_lines("{").is_empty());
        // A live page: its view onto the page.
        let live = lines_in_view(&lines, 200.0, 400.0, 300.0);
        assert_eq!(live[0].1, Rect::new(20.0, 10.0, 100.0, 30.0));
        assert_eq!(live.len(), 2, "what lies below the page is left out");
    }
}
