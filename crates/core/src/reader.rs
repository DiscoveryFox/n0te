//! "Leseansicht" (reader view, 0.51): a web page's article on a clean page of n0te's own, the
//! same on every device.
//!
//! Chrome's own reading mode isn't there in a WebView (nor in WebView2, WebKitGTK or WKWebView),
//! so n0te builds on what Firefox's reader view uses: Mozilla's Readability (bundled unmodified,
//! Apache-2.0, `assets/readability`). After a page loaded, [`check_script`] asks it cheaply
//! whether the page looks like an article (`isProbablyReaderable`): only then the address bar
//! offers the book. Asked for, [`extract_script`] lets Readability find the article in a copy of
//! the page and hands it back as JSON ([`parse_article`]).
//!
//! Everything a page hands over is untrusted (a page's own scripts may change what Readability
//! sees or says): the article's HTML is cleaned again here ([`clean`]: a strict allowlist of
//! elements and attributes, written out anew, web addresses only), the title, byline … are
//! escaped, and the reader page ([`page`]) forbids every script by its Content-Security-Policy.
//! It is loaded into the same tab with the article's address as its base (relative links and
//! pictures work, links open normally); back (or the book again) shows the page as it was.
//! Its look — size, serif or sans, line width, colours (the n0te design's paper at first) —
//! lives in [`Look`]; [`look_script`] changes it in place (numbers and fixed words only).

use std::fmt::Write as _;

use serde::Deserialize;

/// Mozilla Readability's release bundled here (crates/core/assets/readability).
pub const READABILITY_VERSION: &str = "0.6.0";
const READABILITY_JS: &str = include_str!("../assets/readability/Readability.js");
const READERABLE_JS: &str = include_str!("../assets/readability/Readability-readerable.js");

/// The most of an article's HTML a page may hand over (characters; the rest is cut off there).
pub const MAX_CONTENT: usize = 3_000_000;
/// The cleaned article at most (bytes): with the page around it it stays under WebView2's 2 MB
/// for a page from text (`NavigateToString`).
pub const MAX_ARTICLE: usize = 1_400_000;
/// Titles, bylines, site names at most (characters).
const MAX_LINE: usize = 300;
/// Elements nested deeper than this lose their tags (their text stays).
const MAX_DEPTH: usize = 200;

/// What a loaded page says of itself ([`check_script`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Check {
    /// Readability thinks there is an article (the book is offered).
    pub readable: bool,
    /// It is n0te's own reader page.
    pub reader: bool,
    /// The page's language ("de", "en-GB"; "" unknown).
    pub lang: String,
}

/// The script that asks a loaded page whether it has an article (cheap: no parsing), whether it
/// is a reader page already, and its language. Its answer: [`parse_check`].
pub fn check_script() -> String {
    format!(
        "(function(){{var d=document,r=d.documentElement,ok=false,me=!!(r&&r.getAttribute('data-n0te-reader')==='1');\
try{{if(r&&!me&&d.body&&/html/i.test(d.contentType||'text/html')){{ok=(function(){{{READERABLE_JS}\nreturn isProbablyReaderable(d);}})();}}}}catch(e){{ok=false;}}\
var l='';try{{l=(r&&r.getAttribute('lang'))||'';if(!l){{var m=d.querySelector('meta[http-equiv=\"content-language\" i]');l=m?(m.getAttribute('content')||''):'';}}}}catch(e){{}}\
return JSON.stringify({{ok:!!ok,reader:me,lang:String(l).slice(0,35)}});}})()"
    )
}

/// The text inside a script's answer: engines hand a string back as it is (WebKitGTK) or as
/// JSON (WebView2, Android, WKWebView).
pub fn answer_text(answer: &str) -> String {
    let t = answer.trim();
    if t.starts_with('"')
        && let Ok(s) = serde_json::from_str::<String>(t)
    {
        return s;
    }
    t.to_string()
}

/// [`check_script`]'s answer; None when it isn't one.
pub fn parse_check(answer: &str) -> Option<Check> {
    #[derive(Deserialize)]
    struct C {
        #[serde(default)]
        ok: bool,
        #[serde(default)]
        reader: bool,
        #[serde(default)]
        lang: String,
    }
    let c: C = serde_json::from_str(&answer_text(answer)).ok()?;
    Some(Check { readable: c.ok && !c.reader, reader: c.reader, lang: lang_tag(&c.lang) })
}

/// A language tag as n0te keeps it: letters, digits and dashes, at most 35 ("" when it isn't one).
pub fn lang_tag(s: &str) -> String {
    let s = s.trim().replace('_', "-");
    let ok = !s.is_empty() && s.len() <= 35 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && s.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
    if ok { s } else { String::new() }
}

/// The language's main part, lower case ("de-AT" → "de"; "" when there is none).
pub fn primary_lang(tag: &str) -> String {
    let p = lang_tag(tag).split('-').next().unwrap_or_default().to_ascii_lowercase();
    if (2..=3).contains(&p.len()) && p.chars().all(|c| c.is_ascii_lowercase()) { p } else { String::new() }
}

/// The script that lets Readability find the article in a copy of the page (the page itself
/// stays as it is) and hands it over as JSON ("" when there is none): [`parse_article`].
pub fn extract_script() -> String {
    format!(
        "(function(){{var d=document;if(!d.documentElement||!d.body)return '';\
var R=(function(){{{READABILITY_JS}\nreturn Readability;}})();var a=null;\
try{{a=new R(d.cloneNode(true)).parse();}}catch(e){{a=null;}}if(!a||!a.content)return '';\
function meta(q){{var m=d.querySelector(q);return m?(m.getAttribute('content')||''):'';}}\
var img=meta('meta[property=\"og:image\"]')||meta('meta[name=\"twitter:image\"]');try{{img=img?new URL(img,d.baseURI).href:'';}}catch(e){{img='';}}\
var c=String(a.content);if(c.length>{MAX_CONTENT})c=c.slice(0,{MAX_CONTENT});\
function s(v){{return v==null?'':String(v).slice(0,2000);}}\
return JSON.stringify({{title:s(a.title),byline:s(a.byline),site:s(a.siteName),lang:s(a.lang||d.documentElement.getAttribute('lang')),dir:s(a.dir),excerpt:s(a.excerpt),published:s(a.publishedTime),image:s(img),url:s(location.href),content:c}});}})()"
    )
}

/// An article as the reader page shows it (cleaned: [`clean`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Article {
    pub title: String,
    pub byline: String,
    pub site: String,
    /// Its language tag ("" unknown).
    pub lang: String,
    /// Written right to left.
    pub rtl: bool,
    pub excerpt: String,
    /// When it was published, as the page says ("" unknown).
    pub published: String,
    /// The article, cleaned HTML.
    pub content: String,
    /// Words in it.
    pub words: usize,
    /// A picture for its top (the page's preview picture; "" none or the article has pictures).
    pub image: String,
    /// Where it was read (a web address; "" unknown).
    pub url: String,
}

/// [`extract_script`]'s answer, cleaned; None when the page had no article.
pub fn parse_article(answer: &str) -> Option<Article> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct A {
        title: String,
        byline: String,
        site: String,
        lang: String,
        dir: String,
        excerpt: String,
        published: String,
        image: String,
        url: String,
        content: String,
    }
    let text = answer_text(answer);
    if text.is_empty() {
        return None;
    }
    let a: A = serde_json::from_str(&text).ok()?;
    let content = clean(&a.content, MAX_ARTICLE);
    let words = words_of(&content);
    if words == 0 {
        return None;
    }
    let image = if content.contains("<img") { String::new() } else { safe_url(&a.image, Url::Image).filter(|u| u.starts_with("https://") || u.starts_with("http://")).unwrap_or_default() };
    let url = if crate::webshare::is_web(&a.url) { a.url.trim().to_string() } else { String::new() };
    Some(Article {
        title: line(&a.title),
        byline: line(&a.byline),
        site: line(&a.site),
        lang: lang_tag(&a.lang),
        rtl: a.dir.trim().eq_ignore_ascii_case("rtl"),
        excerpt: line(&a.excerpt),
        published: line(&a.published),
        content,
        words,
        image,
        url,
    })
}

/// One line of text: no control characters, spaces collapsed, at most [`MAX_LINE`] characters.
fn line(s: &str) -> String {
    let mut out = String::new();
    for w in s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    if out.chars().count() > MAX_LINE {
        out = out.chars().take(MAX_LINE - 1).collect::<String>() + "…";
    }
    out
}

/// The words of (cleaned) HTML: its text split at spaces.
pub fn words_of(html: &str) -> usize {
    text_of(html).split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count()
}

/// The text of (cleaned) HTML: tags out, the common character references read.
pub fn text_of(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    decode(&out)
}

/// Minutes to read `words` (about 200 a minute; at least 1).
pub fn reading_minutes(words: usize) -> u32 {
    (words.div_ceil(200)).max(1) as u32
}

// --- cleaning ------------------------------------------------------------------------------------

/// What kind of address an attribute takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Url {
    /// A link: web pages, mail, phone, a place in the page.
    Link,
    /// A picture: web addresses, pictures inside the page (`data:image/…`, not SVG).
    Image,
}

/// The element as it is written out (others: its tags go, its text stays).
fn kept(tag: &str) -> Option<&'static str> {
    Some(match tag {
        "p" => "p",
        "div" | "section" | "article" | "main" | "header" | "footer" | "hgroup" | "center" => "div",
        "h1" => "h1",
        "h2" => "h2",
        "h3" => "h3",
        "h4" => "h4",
        "h5" => "h5",
        "h6" => "h6",
        "ul" => "ul",
        "ol" => "ol",
        "li" => "li",
        "dl" => "dl",
        "dt" => "dt",
        "dd" => "dd",
        "blockquote" => "blockquote",
        "pre" => "pre",
        "code" => "code",
        "kbd" => "kbd",
        "samp" => "samp",
        "var" => "var",
        "table" => "table",
        "caption" => "caption",
        "colgroup" => "colgroup",
        "col" => "col",
        "thead" => "thead",
        "tbody" => "tbody",
        "tfoot" => "tfoot",
        "tr" => "tr",
        "th" => "th",
        "td" => "td",
        "figure" => "figure",
        "figcaption" => "figcaption",
        "img" => "img",
        "a" => "a",
        "span" | "font" => "span",
        "b" => "b",
        "strong" => "strong",
        "i" => "i",
        "em" => "em",
        "u" => "u",
        "s" | "strike" => "s",
        "del" => "del",
        "ins" => "ins",
        "mark" => "mark",
        "small" => "small",
        "big" => "span",
        "sub" => "sub",
        "sup" => "sup",
        "abbr" | "acronym" => "abbr",
        "cite" => "cite",
        "q" => "q",
        "dfn" => "dfn",
        "time" => "time",
        "br" => "br",
        "hr" => "hr",
        "wbr" => "wbr",
        "bdi" => "bdi",
        "bdo" => "bdo",
        "ruby" => "ruby",
        "rt" => "rt",
        "rp" => "rp",
        "details" => "details",
        "summary" => "summary",
        "address" => "address",
        _ => return None,
    })
}

/// Elements that go with everything in them.
fn dropped(tag: &str) -> bool {
    matches!(
        tag,
        "script"
            | "style"
            | "noscript"
            | "template"
            | "iframe"
            | "frame"
            | "frameset"
            | "object"
            | "embed"
            | "applet"
            | "form"
            | "input"
            | "button"
            | "select"
            | "option"
            | "optgroup"
            | "datalist"
            | "textarea"
            | "canvas"
            | "svg"
            | "math"
            | "audio"
            | "video"
            | "source"
            | "track"
            | "map"
            | "area"
            | "link"
            | "meta"
            | "base"
            | "head"
            | "title"
            | "dialog"
            | "portal"
            | "slot"
            | "noembed"
            | "noframes"
            | "xmp"
            | "plaintext"
            | "param"
            | "nav"
            | "aside"
            | "menu"
            | "fencedframe"
            | "search"
    )
}

/// Elements whose content is text up to their end tag (no tags inside).
fn raw_text(tag: &str) -> bool {
    matches!(tag, "script" | "style" | "textarea" | "title" | "xmp" | "iframe" | "noembed" | "noframes" | "noscript" | "plaintext")
}

/// Elements without an end tag.
fn void(tag: &str) -> bool {
    matches!(tag, "br" | "hr" | "img" | "wbr" | "col" | "input" | "source" | "track" | "area" | "embed" | "link" | "meta" | "base" | "param" | "frame")
}

/// A tag as read: its name (lower case), end tag or not, attributes (names lower case, values
/// with character references read) and where it ends (after its `>`).
struct Tag {
    name: String,
    close: bool,
    attrs: Vec<(String, String)>,
    end: usize,
}

fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)
}

/// The tag starting at `at` (a `<`), or None when that `<` starts no tag (it is text then).
fn parse_tag(s: &str, at: usize) -> Option<Tag> {
    let b = s.as_bytes();
    let mut i = at + 1;
    let close = b.get(i) == Some(&b'/');
    if close {
        i += 1;
    }
    if !b.get(i).is_some_and(u8::is_ascii_alphabetic) {
        return None;
    }
    let start = i;
    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'-' || b[i] == b':') {
        i += 1;
    }
    let name = s[start..i].to_ascii_lowercase();
    let mut attrs = Vec::new();
    loop {
        while i < b.len() && (is_space(b[i]) || b[i] == b'/') {
            i += 1;
        }
        match b.get(i) {
            None => return None,
            Some(b'>') => return Some(Tag { name, close, attrs, end: i + 1 }),
            _ => {}
        }
        let n0 = i;
        while i < b.len() && !is_space(b[i]) && b[i] != b'/' && b[i] != b'>' && (b[i] != b'=' || i == n0) {
            i += 1;
        }
        let an = s[n0..i].to_ascii_lowercase();
        while i < b.len() && is_space(b[i]) {
            i += 1;
        }
        let mut value = String::new();
        if b.get(i) == Some(&b'=') {
            i += 1;
            while i < b.len() && is_space(b[i]) {
                i += 1;
            }
            match b.get(i) {
                Some(&q) if q == b'"' || q == b'\'' => {
                    let v0 = i + 1;
                    let rel = b[v0..].iter().position(|&c| c == q)?;
                    value = decode(&s[v0..v0 + rel]);
                    i = v0 + rel + 1;
                }
                Some(_) => {
                    let v0 = i;
                    while i < b.len() && !is_space(b[i]) && b[i] != b'>' {
                        i += 1;
                    }
                    value = decode(&s[v0..i]);
                }
                None => return None,
            }
        }
        if attrs.len() < 64 && !an.is_empty() {
            attrs.push((an, value));
        }
    }
}

/// Character references read: `&amp;` `&lt;` `&gt;` `&quot;` `&apos;` `&nbsp;` and numbers
/// (`&#106;`, `&#x6A`); any other `&` stays as it is (and is written out escaped again).
pub fn decode(s: &str) -> String {
    if !s.contains('&') {
        return s.replace('\0', "");
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let named = [("&amp;", '&'), ("&lt;", '<'), ("&gt;", '>'), ("&quot;", '"'), ("&apos;", '\''), ("&nbsp;", '\u{a0}')];
        if let Some((n, c)) = named.iter().find(|(n, _)| rest.starts_with(n)) {
            out.push(*c);
            rest = &rest[n.len()..];
            continue;
        }
        if let Some(num) = rest.strip_prefix("&#") {
            let (hex, digits) = match num.strip_prefix(['x', 'X']) {
                Some(h) => (true, h),
                None => (false, num),
            };
            let len = digits.bytes().take_while(|c| if hex { c.is_ascii_hexdigit() } else { c.is_ascii_digit() }).count();
            if len > 0 && len <= 8 {
                let v = u32::from_str_radix(&digits[..len], if hex { 16 } else { 10 }).unwrap_or(0xfffd);
                let c = char::from_u32(v).filter(|c| *c != '\0').unwrap_or('\u{fffd}');
                out.push(c);
                let used = 2 + usize::from(hex) + len;
                rest = &rest[used..];
                if let Some(r) = rest.strip_prefix(';') {
                    rest = r;
                }
                continue;
            }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out.replace('\0', "")
}

/// Text or an attribute value written into HTML: `&`, `<`, `>`, `"`, `'` as references.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\0' => {}
            c => out.push(c),
        }
    }
    out
}

/// An address that may stay (tabs and line breaks out, as browsers read it): web addresses,
/// addresses within the page and relative ones (the reader page's base makes them whole), mail
/// and phone for links, pictures in the page (not SVG) for pictures. None for everything else
/// (`javascript:`, `data:text/html`, `file:` …).
fn safe_url(v: &str, kind: Url) -> Option<String> {
    let v: String = v.chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
    let v = v.trim_matches(|c: char| c <= ' ');
    let limit = if kind == Url::Image && v.starts_with("data:") { 300_000 } else { 4096 };
    if v.is_empty() || v.len() > limit {
        return None;
    }
    let lower = v.to_ascii_lowercase();
    let scheme = lower.find(':').map(|e| &lower[..e]).filter(|h| h.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && h.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')));
    let ok = match scheme {
        None => true,
        Some("http" | "https") => true,
        Some("mailto" | "tel") => kind == Url::Link,
        Some("data") => kind == Url::Image && ["data:image/png", "data:image/jpeg", "data:image/jpg", "data:image/gif", "data:image/webp", "data:image/avif"].iter().any(|p| lower.starts_with(p)),
        Some(_) => false,
    };
    ok.then(|| v.to_string())
}

/// A `srcset`'s candidates that may stay (each a safe picture address with a width or density).
fn safe_srcset(v: &str) -> Option<String> {
    let mut out = Vec::new();
    for cand in v.split(',').map(str::trim).filter(|c| !c.is_empty()).take(16) {
        let mut parts = cand.split_whitespace();
        let url = parts.next()?;
        let desc = parts.next().unwrap_or("");
        if parts.next().is_some() || url.starts_with("data:") {
            return None;
        }
        let url = safe_url(url, Url::Image)?;
        let desc_ok = desc.is_empty() || (desc.len() <= 8 && desc[..desc.len() - 1].parse::<f32>().is_ok_and(|n| n > 0.0) && (desc.ends_with('w') || desc.ends_with('x')));
        if !desc_ok || url.contains(',') {
            return None;
        }
        out.push(if desc.is_empty() { url } else { format!("{url} {desc}") });
    }
    (!out.is_empty()).then(|| out.join(", "))
}

/// A picture's inline style, of which only sizes and the vertical place stay (formula pictures
/// sit on the line with them): `width`, `height`, `vertical-align` in ex, em, px or %.
fn safe_style(v: &str) -> Option<String> {
    let mut out = Vec::new();
    for decl in v.split(';').take(12) {
        let Some((p, val)) = decl.split_once(':') else { continue };
        let (p, val) = (p.trim().to_ascii_lowercase(), val.trim().to_ascii_lowercase());
        if !matches!(p.as_str(), "width" | "height" | "vertical-align") {
            continue;
        }
        let unit = ["ex", "em", "px", "%"].iter().find(|u| val.ends_with(**u));
        let ok = unit.is_some_and(|u| val[..val.len() - u.len()].parse::<f32>().is_ok_and(|n| n.is_finite() && n.abs() < 10_000.0)) && val.len() <= 12;
        if ok {
            out.push(format!("{p}:{val}"));
        }
    }
    (!out.is_empty()).then(|| out.join(";"))
}

fn token_ok(v: &str, max: usize, extra: &[char]) -> bool {
    !v.is_empty() && v.len() <= max && v.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(&c))
}

/// The attributes of element `tag` (as written out) that stay, values made safe (None: the
/// element goes — a picture without a picture).
fn attrs_of(tag: &str, attrs: &[(String, String)]) -> Option<Vec<(&'static str, String)>> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut add = |n: &'static str, v: String| {
        if !out.iter().any(|(k, _)| *k == n) {
            out.push((n, v));
        }
    };
    for (n, v) in attrs {
        let v = v.trim();
        match (tag, n.as_str()) {
            (_, "lang") if token_ok(v, 35, &['-']) => add("lang", v.into()),
            (_, "dir") if matches!(v.to_ascii_lowercase().as_str(), "ltr" | "rtl" | "auto") => add("dir", v.to_ascii_lowercase()),
            (_, "id") if token_ok(v, 100, &['-', '_', ':', '.']) => add("id", v.into()),
            (_, "title") if v.len() <= 500 => add("title", v.into()),
            ("a", "href") => {
                if let Some(u) = safe_url(v, Url::Link) {
                    add("href", u);
                }
            }
            ("a", "name") if token_ok(v, 100, &['-', '_', ':', '.']) => add("name", v.into()),
            ("img", "src") => {
                if let Some(u) = safe_url(v, Url::Image) {
                    add("src", u);
                }
            }
            ("img", "srcset") => {
                if let Some(s) = safe_srcset(v) {
                    add("srcset", s);
                }
            }
            ("img", "sizes") if token_ok(v, 200, &[' ', '(', ')', ',', '.', '%', ':', '-']) => add("sizes", v.into()),
            ("img", "alt") if v.len() <= 1000 => add("alt", v.into()),
            ("img", "width" | "height") if token_ok(v, 5, &[]) && v.chars().all(|c| c.is_ascii_digit()) => add(if n == "width" { "width" } else { "height" }, v.into()),
            ("img", "style") => {
                if let Some(s) = safe_style(v) {
                    add("style", s);
                }
            }
            ("ol", "start") if v.trim_start_matches('-').chars().all(|c| c.is_ascii_digit()) && !v.is_empty() && v.len() <= 7 => add("start", v.into()),
            ("ol", "reversed") => add("reversed", String::new()),
            ("ol", "type") if matches!(v, "1" | "a" | "A" | "i" | "I") => add("type", v.into()),
            ("li", "value") if token_ok(v, 7, &[]) && v.chars().all(|c| c.is_ascii_digit()) => add("value", v.into()),
            ("td" | "th", "colspan" | "rowspan") if token_ok(v, 3, &[]) && v.chars().all(|c| c.is_ascii_digit()) => add(if n == "colspan" { "colspan" } else { "rowspan" }, v.into()),
            ("th", "scope") if matches!(v, "row" | "col" | "rowgroup" | "colgroup") => add("scope", v.into()),
            ("col" | "colgroup", "span") if token_ok(v, 3, &[]) && v.chars().all(|c| c.is_ascii_digit()) => add("span", v.into()),
            ("time", "datetime") if token_ok(v, 40, &['-', ':', '.', '+', ' ', 'T', 'Z']) => add("datetime", v.into()),
            ("details", "open") => add("open", String::new()),
            _ => {}
        }
    }
    if tag == "img" {
        if !out.iter().any(|(k, _)| *k == "src") {
            // The first picture of a srcset, else none at all.
            let first = out.iter().find(|(k, _)| *k == "srcset").and_then(|(_, s)| s.split(',').next()).and_then(|c| c.split_whitespace().next()).map(str::to_string);
            out.push(("src", first?));
        }
        out.push(("loading", "lazy".into()));
        out.push(("decoding", "async".into()));
    }
    Some(out)
}

/// Where the end tag `</name` of a raw text element starting at `from` ends (after its `>`).
fn raw_end(s: &str, from: usize, name: &str) -> usize {
    let b = s.as_bytes();
    let mut i = from;
    while let Some(p) = s[i..].find("</") {
        let at = i + p;
        let n = &b[at + 2..(at + 2 + name.len()).min(b.len())];
        if n.eq_ignore_ascii_case(name.as_bytes()) && b.get(at + 2 + name.len()).is_none_or(|c| is_space(*c) || *c == b'>' || *c == b'/') {
            return s[at..].find('>').map_or(b.len(), |e| at + e + 1);
        }
        i = at + 2;
    }
    b.len()
}

/// Where a dropped element `name` whose start tag ended at `from` ends: after its end tag (the
/// same element inside it counted), raw text inside skipped whole.
fn dropped_end(s: &str, from: usize, name: &str) -> usize {
    let b = s.as_bytes();
    let mut depth = 1usize;
    let mut i = from;
    while i < b.len() {
        let Some(p) = s[i..].find('<') else { return b.len() };
        let at = i + p;
        if s[at..].starts_with("<!--") {
            i = s[at + 4..].find("-->").map_or(b.len(), |e| at + 4 + e + 3);
            continue;
        }
        match parse_tag(s, at) {
            Some(t) => {
                i = t.end;
                if t.name == name {
                    if t.close {
                        depth -= 1;
                        if depth == 0 {
                            return t.end;
                        }
                    } else if !void(name) {
                        depth += 1;
                    }
                } else if !t.close && raw_text(&t.name) {
                    i = raw_end(s, t.end, &t.name);
                }
            }
            None => i = at + 1,
        }
    }
    b.len()
}

/// The article's HTML as the reader page takes it: only the elements and attributes allowed,
/// written out anew (so whatever came in, what goes out is plain, well-formed HTML), addresses
/// checked; scripts, styles, frames, forms, media, SVG and MathML go with what is in them; at
/// most about `max` bytes (open elements are closed at the end).
pub fn clean(html: &str, max: usize) -> String {
    let b = html.as_bytes();
    let mut out = String::with_capacity(html.len().min(max) + 64);
    let mut open: Vec<&'static str> = Vec::new();
    let mut i = 0;
    let mut text_from = 0;
    let push_text = |out: &mut String, t: &str| {
        for c in t.chars() {
            match c {
                '\0' => {}
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                c => out.push(c),
            }
        }
    };
    while i < b.len() && out.len() < max {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        push_text(&mut out, &html[text_from..i]);
        if html[i..].starts_with("<!--") {
            i = html[i + 4..].find("-->").map_or(b.len(), |e| i + 4 + e + 3);
            text_from = i;
            continue;
        }
        if matches!(b.get(i + 1), Some(b'!' | b'?')) {
            i = html[i..].find('>').map_or(b.len(), |e| i + e + 1);
            text_from = i;
            continue;
        }
        let Some(t) = parse_tag(html, i) else {
            out.push_str("&lt;");
            i += 1;
            text_from = i;
            continue;
        };
        i = t.end;
        text_from = i;
        if t.close {
            if let Some(name) = kept(&t.name)
                && let Some(at) = open.iter().rposition(|o| *o == name)
            {
                while open.len() > at {
                    let o = open.pop().unwrap_or_default();
                    let _ = write!(out, "</{o}>");
                }
            }
            continue;
        }
        if raw_text(&t.name) {
            i = raw_end(html, t.end, &t.name);
            text_from = i;
            continue;
        }
        if dropped(&t.name) {
            if !void(&t.name) {
                i = dropped_end(html, t.end, &t.name);
                text_from = i;
            }
            continue;
        }
        let Some(name) = kept(&t.name) else { continue };
        let Some(attrs) = attrs_of(name, &t.attrs) else { continue };
        if !void(name) && open.len() >= MAX_DEPTH {
            continue;
        }
        out.push('<');
        out.push_str(name);
        for (k, v) in attrs {
            if v.is_empty() && matches!(k, "reversed" | "open") {
                let _ = write!(out, " {k}");
            } else {
                let _ = write!(out, " {k}=\"{}\"", esc(&v));
            }
        }
        out.push('>');
        if !void(name) {
            open.push(name);
        }
    }
    if out.len() < max {
        push_text(&mut out, &html[text_from.min(b.len())..]);
    }
    while let Some(o) = open.pop() {
        let _ = write!(out, "</{o}>");
    }
    out
}

// --- the look ------------------------------------------------------------------------------------

/// The reader page's font for the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Font {
    #[default]
    Serif,
    Sans,
}

/// How wide its lines are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Width {
    Narrow,
    #[default]
    Normal,
    Wide,
}

/// Its colours: the n0te design's (paper in light designs, the design's dark in dark ones), or
/// light, sepia, dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    Auto,
    Light,
    Sepia,
    Dark,
}

/// The text sizes to step through (px).
pub const SIZES: [u32; 9] = [14, 15, 16, 17, 18, 20, 22, 25, 28];
/// The size at first ([`SIZES`] index: 18 px).
pub const SIZE_DEFAULT: u8 = 4;

/// How the reader page looks (Einstellungen › Browser keeps it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    /// [`SIZES`] index.
    pub size: u8,
    pub font: Font,
    pub width: Width,
    pub theme: Theme,
}

impl Default for Look {
    fn default() -> Self {
        Look { size: SIZE_DEFAULT, font: Font::Serif, width: Width::Normal, theme: Theme::Auto }
    }
}

impl Font {
    pub const ALL: [Font; 2] = [Font::Serif, Font::Sans];
    pub fn key(self) -> &'static str {
        match self {
            Font::Serif => "serif",
            Font::Sans => "sans",
        }
    }
    pub fn from_key(k: &str) -> Option<Font> {
        Font::ALL.into_iter().find(|f| f.key() == k)
    }
}

impl Width {
    pub const ALL: [Width; 3] = [Width::Narrow, Width::Normal, Width::Wide];
    pub fn key(self) -> &'static str {
        match self {
            Width::Narrow => "narrow",
            Width::Normal => "normal",
            Width::Wide => "wide",
        }
    }
    pub fn from_key(k: &str) -> Option<Width> {
        Width::ALL.into_iter().find(|f| f.key() == k)
    }
}

impl Theme {
    pub const ALL: [Theme; 4] = [Theme::Auto, Theme::Light, Theme::Sepia, Theme::Dark];
    pub fn key(self) -> &'static str {
        match self {
            Theme::Auto => "auto",
            Theme::Light => "light",
            Theme::Sepia => "sepia",
            Theme::Dark => "dark",
        }
    }
    pub fn from_key(k: &str) -> Option<Theme> {
        Theme::ALL.into_iter().find(|f| f.key() == k)
    }
}

impl Look {
    /// As the settings keep it: "4 serif normal auto".
    pub fn key(&self) -> String {
        format!("{} {} {} {}", self.size.min(SIZES.len() as u8 - 1), self.font.key(), self.width.key(), self.theme.key())
    }

    /// From the settings (what isn't understood stays as at first).
    pub fn parse(s: &str) -> Look {
        let mut l = Look::default();
        for w in s.split_whitespace() {
            if let Ok(n) = w.parse::<u8>() {
                l.size = n.min(SIZES.len() as u8 - 1);
            } else if let Some(f) = Font::from_key(w) {
                l.font = f;
            } else if let Some(x) = Width::from_key(w) {
                l.width = x;
            } else if let Some(t) = Theme::from_key(w) {
                l.theme = t;
            }
        }
        l
    }

    /// The text size (px).
    pub fn px(&self) -> u32 {
        SIZES[usize::from(self.size).min(SIZES.len() - 1)]
    }

    /// One step bigger (`up`) or smaller; the same at the ends.
    pub fn step(&self, up: bool) -> Look {
        let size = if up { (self.size + 1).min(SIZES.len() as u8 - 1) } else { self.size.saturating_sub(1) };
        Look { size, ..*self }
    }
}

/// The design's colours the reader page takes for [`Theme::Auto`] (0xRRGGBB).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paper {
    /// A dark design: its own dark background and text; a light one: its paper with dark ink.
    pub dark: bool,
    pub background: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub border: u32,
    /// The page's tint (always light).
    pub paper: u32,
}

impl Default for Paper {
    fn default() -> Self {
        Paper { dark: false, background: 0x111111, text: 0xeeeeee, muted: 0x999999, accent: 0xd71921, border: 0x333333, paper: 0xfbfaf6 }
    }
}

impl From<(&crate::design::Colors, bool)> for Paper {
    fn from((c, dark): (&crate::design::Colors, bool)) -> Self {
        Paper { dark, background: c.background, text: c.text, muted: c.muted, accent: c.accent, border: c.border, paper: c.paper }
    }
}

fn hex(c: u32) -> String {
    format!("#{:06x}", c & 0xff_ffff)
}

/// The CSS colours of [`Theme::Auto`] for `p`: background, ink, quiet text, links, lines.
fn auto_colours(p: &Paper) -> [u32; 5] {
    use crate::design::{contrast, mix};
    let (bg, ink) = if p.dark { (p.background, p.text) } else { (p.paper, 0x1d1d1f) };
    let muted = mix(ink, bg, 0.42);
    let link = if contrast(p.accent, bg) >= 3.0 { p.accent } else if p.dark { 0x7fb2ff } else { 0x0b57d0 };
    let rule = mix(ink, bg, 0.82);
    [bg, ink, muted, link, rule]
}

/// The look's script for a reader page that shows (only fixed words and numbers in it): the
/// page changes in place, where it is stays.
pub fn look_script(look: &Look) -> String {
    format!(
        "(function(){{var r=document.documentElement;if(!r||r.getAttribute('data-n0te-reader')!=='1')return 0;r.setAttribute('data-theme','{}');r.setAttribute('data-font','{}');r.setAttribute('data-width','{}');r.style.setProperty('--size','{}px');return 1;}})()",
        look.theme.key(),
        look.font.key(),
        look.width.key(),
        look.px()
    )
}

/// A date the page gave ("2025-03-01T10:00:00Z", "2025-03-01") as people write it, else "".
pub fn shown_date(s: &str, english: bool) -> String {
    let s = s.trim();
    let d = s.get(..10).unwrap_or("");
    let parts: Vec<&str> = d.split('-').collect();
    let [y, m, day] = parts[..] else { return String::new() };
    let (Ok(y), Ok(m), Ok(day)) = (y.parse::<u32>(), m.parse::<usize>(), day.parse::<u32>()) else { return String::new() };
    if !(1900..=2200).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&day) {
        return String::new();
    }
    const DE: [&str; 12] = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];
    const EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    if english { format!("{day} {} {y}", EN[m - 1]) } else { format!("{day}. {} {y}", DE[m - 1]) }
}

/// Base64 (standard alphabet, padded).
pub fn base64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        out.push(A[(n >> 18) as usize & 63] as char);
        out.push(A[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { A[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { A[n as usize & 63] as char } else { '=' });
    }
    out
}

/// The reader page's style: colours for each theme (the design's for "auto"), sizes, widths,
/// the article's elements.
fn css(p: &Paper, head_font: bool) -> String {
    let [bg, ink, muted, link, rule] = auto_colours(p);
    let font = if head_font { "@font-face{font-family:'n0te-head';src:url(data:font/ttf;base64,HEADFONT) format('truetype');font-weight:400 700;font-display:swap}" } else { "" };
    format!(
        "{font}\
html{{--bg:{bg};--ink:{ink};--muted:{muted};--link:{link};--rule:{rule};--code:rgba(127,127,127,.12);--measure:40em;color-scheme:{scheme};background:var(--bg);color:var(--ink);font-size:var(--size,18px);-webkit-text-size-adjust:100%;text-size-adjust:100%}}\
html[data-theme=light]{{--bg:#fbfbf8;--ink:#1d1d1f;--muted:#6c6c70;--link:#0b57d0;--rule:#dedcd6;color-scheme:only light}}\
html[data-theme=sepia]{{--bg:#f4ecd8;--ink:#433422;--muted:#7d6b54;--link:#8a4b14;--rule:#dccfb0;color-scheme:only light}}\
html[data-theme=dark]{{--bg:#1b1b1d;--ink:#e7e6e1;--muted:#9c9ba0;--link:#8ab4ff;--rule:#38383b;--code:rgba(255,255,255,.08);color-scheme:dark}}\
html[data-width=narrow]{{--measure:32em}}html[data-width=wide]{{--measure:52em}}\
body{{margin:0;padding:44px 22px 96px;background:var(--bg);color:var(--ink)}}\
main{{max-width:var(--measure);margin:0 auto}}\
.n0te-body,.n0te-meta,.n0te-source{{font-family:'Noto Serif','Noto Serif Display',ui-serif,Georgia,Cambria,'Times New Roman',serif}}\
html[data-font=sans] .n0te-body,html[data-font=sans] .n0te-meta,html[data-font=sans] .n0te-source{{font-family:system-ui,-apple-system,'Segoe UI',Roboto,'Noto Sans',Ubuntu,Cantarell,'Helvetica Neue',Arial,sans-serif}}\
.n0te-site{{font-family:'n0te-head','Space Grotesk',system-ui,sans-serif;font-size:.78em;letter-spacing:.06em;text-transform:uppercase;color:var(--muted);margin:0 0 .7em}}\
.n0te-title{{font-family:'n0te-head','Space Grotesk',system-ui,sans-serif;font-weight:600;font-size:2.05em;line-height:1.14;letter-spacing:-.01em;margin:0 0 .45em;overflow-wrap:break-word}}\
.n0te-meta{{color:var(--muted);font-size:.86em;margin:0 0 1.6em}}.n0te-meta span+span:before{{content:'\\00b7';margin:0 .55em}}\
.n0te-lead{{margin:0 0 1.6em}}.n0te-lead img{{width:100%;height:auto;border-radius:10px;display:block}}\
.n0te-body{{line-height:1.62;overflow-wrap:break-word;hyphens:auto;-webkit-hyphens:auto}}\
.n0te-body p,.n0te-body ul,.n0te-body ol,.n0te-body dl,.n0te-body table,.n0te-body pre,.n0te-body figure,.n0te-body blockquote{{margin:0 0 1.05em}}\
.n0te-body h1,.n0te-body h2,.n0te-body h3,.n0te-body h4,.n0te-body h5,.n0te-body h6{{font-family:'n0te-head','Space Grotesk',system-ui,sans-serif;line-height:1.25;margin:1.6em 0 .55em;font-weight:600}}\
.n0te-body h1{{font-size:1.5em}}.n0te-body h2{{font-size:1.32em}}.n0te-body h3{{font-size:1.15em}}.n0te-body h4,.n0te-body h5,.n0te-body h6{{font-size:1em}}\
.n0te-body a,.n0te-source a{{color:var(--link);text-decoration-thickness:1px;text-underline-offset:2px}}\
.n0te-body img{{max-width:100%;height:auto}}.n0te-body figure{{margin-left:0;margin-right:0}}.n0te-body figure img{{display:block;margin:0 auto;border-radius:6px}}\
.n0te-body figcaption,.n0te-body caption{{color:var(--muted);font-size:.84em;line-height:1.45;margin-top:.5em;text-align:left}}\
.n0te-body blockquote{{border-left:3px solid var(--link);padding:.1em 0 .1em 1em;margin-left:0;color:var(--ink);font-style:italic}}\
.n0te-body pre{{background:var(--code);padding:.8em 1em;border-radius:8px;overflow-x:auto;line-height:1.45;font-size:.86em}}\
.n0te-body code,.n0te-body kbd,.n0te-body samp{{font-family:'Space Mono',ui-monospace,'SF Mono',Menlo,Consolas,'DejaVu Sans Mono',monospace;font-size:.88em}}\
.n0te-body :not(pre)>code{{background:var(--code);padding:.08em .3em;border-radius:4px}}\
.n0te-body table{{border-collapse:collapse;display:block;max-width:100%;overflow-x:auto;font-size:.9em}}\
.n0te-body th,.n0te-body td{{border:1px solid var(--rule);padding:.35em .6em;vertical-align:top;text-align:left}}.n0te-body th{{background:var(--code)}}\
.n0te-body hr,.n0te-source{{border:0;border-top:1px solid var(--rule)}}.n0te-body li{{margin:.25em 0}}\
.n0te-source{{margin-top:2.4em;padding-top:1em;color:var(--muted);font-size:.8em;overflow-wrap:anywhere}}\
@media (max-width:520px){{body{{padding:28px 16px 80px}}.n0te-title{{font-size:1.7em}}}}\
@media print{{body{{padding:0}}a{{color:inherit}}}}",
        bg = hex(bg),
        ink = hex(ink),
        muted = hex(muted),
        link = hex(link),
        rule = hex(rule),
        // (Its own colours: no engine darkens or lightens them.)
        scheme = if p.dark { "dark" } else { "only light" },
    )
}

/// The reader page for `a` (read at `a.url`): n0te's own HTML, every script forbidden, the
/// article's address as its base; title, site, byline, date and reading time at its top, the
/// page's preview picture when the article has none, the article, its source at the end.
/// `head_font`: the font file for the headings (n0te's Space Grotesk; None: the system's).
pub fn page(a: &Article, look: &Look, paper: &Paper, english: bool, head_font: Option<&[u8]>) -> String {
    let lang = if a.lang.is_empty() { "und".to_string() } else { a.lang.clone() };
    let host = crate::webshare::shown(&a.url);
    let mut top = String::new();
    let site = if a.site.is_empty() { host.clone() } else { a.site.clone() };
    if !site.is_empty() {
        let _ = write!(top, "<div class=\"n0te-site\">{}</div>", esc(&site));
    }
    let title = if a.title.is_empty() { site.clone() } else { a.title.clone() };
    let _ = write!(top, "<h1 class=\"n0te-title\">{}</h1>", esc(&title));
    let mut meta: Vec<String> = Vec::new();
    if !a.byline.is_empty() {
        meta.push(a.byline.clone());
    }
    let date = shown_date(&a.published, english);
    if !date.is_empty() {
        meta.push(date);
    }
    let mins = reading_minutes(a.words);
    meta.push(if english { format!("{mins} min read") } else { format!("{mins} Min. Lesezeit") });
    let _ = write!(top, "<div class=\"n0te-meta\">{}</div>", meta.iter().map(|m| format!("<span>{}</span>", esc(m))).collect::<String>());
    if !a.image.is_empty() {
        let _ = write!(top, "<figure class=\"n0te-lead\"><img src=\"{}\" alt=\"\" loading=\"lazy\"></figure>", esc(&a.image));
    }
    let base = if crate::webshare::is_web(&a.url) { format!("<base href=\"{}\">", esc(&a.url)) } else { String::new() };
    let source = if a.url.is_empty() {
        String::new()
    } else {
        format!("<footer class=\"n0te-source\">{} <a href=\"{}\">{}</a></footer>", if english { "Source:" } else { "Quelle:" }, esc(&a.url), esc(&crate::webshare::shown_full(&a.url)))
    };
    let mut style = css(paper, head_font.is_some());
    if let Some(f) = head_font {
        style = style.replace("HEADFONT", &base64(f));
    }
    format!(
        "<!DOCTYPE html><html lang=\"{lang}\" dir=\"{dir}\" data-n0te-reader=\"1\" data-theme=\"{theme}\" data-font=\"{font}\" data-width=\"{width}\" style=\"--size:{px}px\"><head><meta charset=\"utf-8\">\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src http: https: data:; style-src 'unsafe-inline'; font-src data:; base-uri http: https:; form-action 'none'\">\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><meta name=\"n0te-reader\" content=\"1\">{base}<title>{title}</title><style>{style}</style></head>\
<body><main class=\"n0te-reader\"><header>{top}</header><article class=\"n0te-body\">{content}</article>{source}</main></body></html>",
        lang = esc(&lang),
        dir = if a.rtl { "rtl" } else { "ltr" },
        theme = look.theme.key(),
        font = look.font.key(),
        width = look.width.key(),
        px = look.px(),
        title = esc(&title),
        content = a.content,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scripts_carry_readability_whole() {
        let c = check_script();
        assert!(c.contains("function isProbablyReaderable") && c.starts_with("(function(){") && c.ends_with("})()"), "{}", &c[..80]);
        let e = extract_script();
        assert!(e.contains("function Readability(doc, options)") && e.contains("cloneNode(true)") && e.ends_with("})()"));
        assert!(READABILITY_JS.contains("Copyright (c) 2010 Arc90 Inc"));
    }

    #[test]
    fn answers_come_as_text_or_json() {
        let c = parse_check(r#""{\"ok\":true,\"reader\":false,\"lang\":\"de-DE\"}""#).unwrap();
        assert_eq!(c, Check { readable: true, reader: false, lang: "de-DE".into() });
        let c = parse_check(r#"{"ok":true,"reader":true,"lang":"<b>"}"#).unwrap();
        assert!(!c.readable && c.reader && c.lang.is_empty(), "a reader page offers no reader; a lang that isn't one goes");
        assert!(parse_check("null").is_none() && parse_check("").is_none() && parse_check("[1]").is_none());
        assert_eq!(primary_lang("pt-BR"), "pt");
        assert_eq!(primary_lang("x"), "");
        assert_eq!(answer_text("\"a\\\"b\""), "a\"b");
        assert_eq!(answer_text("{\"x\":1}"), "{\"x\":1}");
    }

    #[test]
    fn cleaning_keeps_the_article_and_nothing_that_runs() {
        let dirty = r#"<div id="readability-page-1" class="page"><h2 onclick="x()">Hi <b>there</b></h2>
<p style="color:red">A <a href="javascript:alert(1)">bad</a> and a <a href="/wiki/Good" title="t">good</a> link &amp; more.</p>
<script>alert("<p>no</p>")</script><style>p{}</style><iframe src="https://evil"></iframe>
<img src="x.png" onerror="alert(1)" alt="A &quot;pic&quot;"><img src="javascript:alert(1)"><img src="data:image/svg+xml;base64,AAA">
<svg><script>alert(1)</script><text>svg text</text></svg><form><input value="x"><button>go</button></form>
<table><tr><td colspan="2" onmouseover="x">cell</td></tr></table><pre><code>let a = 1 &lt; 2;</code></pre>
<a href=" &#106;avascript:alert(1)">entity</a><a href="java&#x09;script:alert(1)">tab</a><a href="JaVaScRiPt:x">case</a>
<p>after <unknown>kept text</unknown> &lt;b&gt;</p></div>"#;
        let c = clean(dirty, MAX_ARTICLE);
        for bad in ["onclick", "onerror", "onmouseover", "javascript", "JaVaScRiPt", "<script", "<style", "<iframe", "<svg", "<form", "<input", "<button", "svg text", "alert", "style=\"color", "class="] {
            assert!(!c.to_ascii_lowercase().contains(&bad.to_ascii_lowercase()), "{bad} in {c}");
        }
        for good in [
            "<div id=\"readability-page-1\">",
            "<h2>Hi <b>there</b></h2>",
            "<a href=\"/wiki/Good\" title=\"t\">good</a>",
            "&amp; more",
            "<a>bad</a>",
            "<img src=\"x.png\" alt=\"A &quot;pic&quot;\" loading=\"lazy\" decoding=\"async\">",
            "<td colspan=\"2\">cell</td>",
            "<pre><code>let a = 1 &lt; 2;</code></pre>",
            "kept text",
            "&lt;b&gt;",
        ] {
            assert!(c.contains(good), "{good} missing in {c}");
        }
        assert_eq!(c.matches("<img").count(), 1, "pictures with bad addresses go: {c}");
    }

    #[test]
    fn cleaning_survives_broken_and_hostile_html() {
        for nasty in [
            "<p>open <b>never closed",
            "<a href=\"x",
            "<<<>>>< p>",
            "</p></div></b>text",
            "<p a=b c='d' e=\"f\" g>x</p>",
            "<img src=x.png/>",
            "<scr<script>ipt>alert(1)</script>",
            "<script>never ends",
            "<svg><svg></svg>still svg</svg>after",
            "<!-- <script>x</script> -->c",
            "<p\u{0}>nul\u{0}</p>",
            "<style>a{}</STYLE >s",
            "<a href=\"https://x.de/?a=1&amp;b=2\">q</a>",
            "\u{1F600}<p>ünïcödé</p>",
            &"<div>".repeat(500),
        ] {
            let c = clean(nasty, MAX_ARTICLE);
            assert!(!c.contains("<script") && !c.contains("alert(1)</") && !c.contains('\0'), "{nasty:?} → {c:?}");
            // Every tag written is closed again.
            for t in ["p", "b", "a", "div"] {
                assert_eq!(c.matches(&format!("<{t}>")).count() + c.matches(&format!("<{t} ")).count(), c.matches(&format!("</{t}>")).count(), "{nasty:?} → {c:?}");
            }
        }
        assert_eq!(clean("<p>open <b>never closed", 100), "<p>open <b>never closed</b></p>");
        assert_eq!(clean("<svg><svg></svg>still svg</svg>after", 100), "after");
        assert_eq!(clean("<scr<script>ipt>alert(1)</script>", 100), "ipt&gt;alert(1)", "an odd tag that isn't script: its text is only text");
        assert!(clean("<a href=\"https://x.de/?a=1&amp;b=2\">q</a>", 100).contains("href=\"https://x.de/?a=1&amp;b=2\""));
        assert!(clean(&"<div>".repeat(500), MAX_ARTICLE).matches("<div>").count() == MAX_DEPTH);
        // Long articles are cut, still well-formed.
        let long = "<p>word </p>".repeat(100_000);
        let c = clean(&long, 50_000);
        assert!(c.len() < 50_100 && c.ends_with("</p>"), "{}", c.len());
    }

    #[test]
    fn only_safe_addresses_and_styles_stay() {
        assert_eq!(safe_url(" https://a.de/x ", Url::Link).as_deref(), Some("https://a.de/x"));
        assert_eq!(safe_url("#note-1", Url::Link).as_deref(), Some("#note-1"));
        assert_eq!(safe_url("../a/b:c", Url::Link).as_deref(), Some("../a/b:c"));
        assert_eq!(safe_url("mailto:a@b.de", Url::Link).as_deref(), Some("mailto:a@b.de"));
        assert!(safe_url("mailto:a@b.de", Url::Image).is_none());
        assert!(safe_url("java\nscript:alert(1)", Url::Link).is_none());
        assert!(safe_url("\u{1}javascript:alert(1)", Url::Link).is_none());
        assert!(safe_url("vbscript:x", Url::Link).is_none());
        assert!(safe_url("data:text/html,<script>", Url::Link).is_none());
        assert!(safe_url("data:image/png;base64,AAAA", Url::Image).is_some());
        assert!(safe_url("data:image/svg+xml,<svg>", Url::Image).is_none());
        assert!(safe_url("file:///etc/passwd", Url::Image).is_none());
        assert_eq!(safe_srcset("a.jpg 1x, https://b.de/b.jpg 2x").as_deref(), Some("a.jpg 1x, https://b.de/b.jpg 2x"));
        assert!(safe_srcset("javascript:x 1x").is_none() && safe_srcset("a.jpg 1x 2x").is_none() && safe_srcset("a.jpg evil").is_none());
        assert_eq!(safe_style("vertical-align: -0.838ex; width:13.6ex; height:2.8ex; background:url(x)").as_deref(), Some("vertical-align:-0.838ex;width:13.6ex;height:2.8ex"));
        assert!(safe_style("width:expression(alert(1))").is_none());
        assert_eq!(decode("a&#106b&#x6A;c&amp;&unknown;&#0;"), "ajbjc&&unknown;\u{fffd}");
    }

    #[test]
    fn an_article_from_a_page_becomes_a_reader_page() {
        let json = serde_json::json!({
            "title": "Die <Katze>\n im  Haus",
            "byline": "Von A. Autorin",
            "site": "Zeitung",
            "lang": "de",
            "dir": "ltr",
            "published": "2025-03-01T10:00:00Z",
            "image": "https://img.example/lead.jpg",
            "url": "https://example.org/artikel?id=1&x=\"2\"",
            "content": format!("<p>{}</p><script>evil()</script>", "Wort ".repeat(450)),
        })
        .to_string();
        // Android and WebView2 hand it over as a JSON string.
        let a = parse_article(&serde_json::to_string(&json).unwrap()).unwrap();
        assert_eq!(a.title, "Die <Katze> im Haus");
        assert_eq!(a.words, 450);
        assert_eq!(a.image, "https://img.example/lead.jpg", "no picture in the article: the preview picture leads");
        assert!(!a.content.contains("evil"));
        let html = page(&a, &Look::default(), &Paper::default(), false, Some(b"font"));
        assert!(html.starts_with("<!DOCTYPE html><html lang=\"de\" dir=\"ltr\" data-n0te-reader=\"1\" data-theme=\"auto\" data-font=\"serif\" data-width=\"normal\" style=\"--size:18px\">"), "{}", &html[..200]);
        assert!(html.contains("default-src 'none'") && !html.contains("script-src"), "no scripts at all");
        assert!(html.contains("<title>Die &lt;Katze&gt; im Haus</title>") && html.contains("<h1 class=\"n0te-title\">Die &lt;Katze&gt; im Haus</h1>"));
        assert!(html.contains("<base href=\"https://example.org/artikel?id=1&amp;x=&quot;2&quot;\">"), "the address escaped");
        assert!(html.contains("<span>Von A. Autorin</span><span>1. März 2025</span><span>3 Min. Lesezeit</span>"));
        assert!(html.contains("<div class=\"n0te-site\">Zeitung</div>"));
        assert!(html.contains("<figure class=\"n0te-lead\"><img src=\"https://img.example/lead.jpg\""));
        assert!(html.contains(&format!("src:url(data:font/ttf;base64,{})", base64(b"font"))));
        assert!(html.contains("Quelle: <a href="));
        // A page without an article, or with words only in tags, gives none.
        assert!(parse_article("\"\"").is_none() && parse_article("").is_none());
        assert!(parse_article(&serde_json::json!({"content": "<img src=\"a.png\">"}).to_string()).is_none());
        // The preview picture only when the article has no pictures of its own, web addresses only.
        let b = parse_article(&serde_json::json!({"content": "<p>Text hier.</p><img src=\"a.png\">", "image": "https://x/y.jpg", "url": "javascript:alert(1)"}).to_string()).unwrap();
        assert!(b.image.is_empty() && b.url.is_empty());
        let html = page(&b, &Look::default(), &Paper::default(), true, None);
        assert!(!html.contains("<base") && !html.contains("Source:") && html.contains("1 min read") && !html.contains("HEADFONT") && !html.contains("@font-face"));
    }

    #[test]
    fn the_look_is_kept_and_changes_in_place() {
        let l = Look { size: 7, font: Font::Sans, width: Width::Wide, theme: Theme::Sepia };
        assert_eq!(l.key(), "7 sans wide sepia");
        assert_eq!(Look::parse(&l.key()), l);
        assert_eq!(Look::parse("nonsense 99"), Look { size: SIZES.len() as u8 - 1, ..Look::default() });
        assert_eq!(Look::parse(""), Look::default());
        assert_eq!(l.px(), 25);
        assert_eq!(l.step(true).step(true).step(true).size, 8);
        assert_eq!(Look::default().step(false).px(), 17);
        assert_eq!(Look { size: 0, ..l }.step(false).size, 0);
        let js = look_script(&l);
        assert!(js.contains("'sepia'") && js.contains("'sans'") && js.contains("'wide'") && js.contains("'25px'"), "{js}");
    }

    #[test]
    fn auto_colours_follow_the_design_readably() {
        let light = Paper { dark: false, paper: 0xfdfbf3, accent: 0xffd60a, ..Paper::default() };
        let [bg, ink, _, link, _] = auto_colours(&light);
        assert_eq!(bg, 0xfdfbf3);
        assert_eq!(ink, 0x1d1d1f);
        assert_eq!(link, 0x0b57d0, "a yellow accent can't be read on paper: blue links");
        let dark = Paper { dark: true, background: 0x101010, text: 0xf0f0f0, accent: 0xff453a, ..Paper::default() };
        let [bg, ink, _, link, _] = auto_colours(&dark);
        assert_eq!((bg, ink, link), (0x101010, 0xf0f0f0, 0xff453a));
    }

    #[test]
    fn small_helpers() {
        assert_eq!(reading_minutes(0), 1);
        assert_eq!(reading_minutes(201), 2);
        assert_eq!(shown_date("2024-12-24", true), "24 December 2024");
        assert_eq!(shown_date("gestern", false), "");
        assert_eq!(shown_date("2024-13-01", false), "");
        assert_eq!(base64(b"hello"), "aGVsbG8=");
        assert_eq!(base64(b"hi"), "aGk=");
        assert_eq!(base64(b""), "");
        assert_eq!(text_of("<p>a&amp;b</p><p>c</p>").split_whitespace().collect::<Vec<_>>(), ["a&b", "c"]);
        assert_eq!(line(" a\n\tb  c "), "a b c");
        assert_eq!(esc("<'\"&>"), "&lt;&#39;&quot;&amp;&gt;");
    }
}
