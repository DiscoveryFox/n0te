//! "Vorlesen" (reading aloud, 0.51): a web page's text spoken sentence by sentence, the
//! sentence being read marked in the page and scrolled into view. The same on every device;
//! the voice is the system's (Android TextToSpeech, the web engine's `speechSynthesis` on the
//! desktop and the iPad, speech-dispatcher on Linux where WebKitGTK has none).
//!
//! What is read: the reader page's article (with its title), else the page's main part, or what
//! is selected. [`BLOCKS_JS`] marks the page's text blocks (paragraphs, list items, headings,
//! cells …; `data-n0te-say` on each) and hands their text over (the raw text of their own text
//! nodes, so places in it are places in the page); [`plan`] cuts it into sentences
//! ([`sentences`]: UTF-16 places, as the page counts them); [`mark_script`] marks one in the page
//! (a layer over it, nothing in the text changes) and brings it into view. Every script gets
//! numbers only, or text as JSON (the sentence to speak).

use serde::Deserialize;

/// How fast it reads: the steps offered (1.0 the voice's own pace).
pub const SPEEDS: [f32; 6] = [0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

/// Text taken from a page at most (characters): a very long page is read up to there.
pub const MAX_TEXT: usize = 400_000;
/// Blocks taken at most.
pub const MAX_BLOCKS: usize = 4000;
/// A sentence spoken in one go at most (characters; longer ones are cut at a comma or a space).
pub const MAX_SENTENCE: usize = 360;

/// The block elements whose text is read as one (their own text: not that of blocks inside).
const BLOCKS: &str = "P,LI,H1,H2,H3,H4,H5,H6,BLOCKQUOTE,FIGCAPTION,TD,TH,DD,DT,PRE,CAPTION,SUMMARY,DIV,SECTION,ARTICLE,MAIN,BODY,HEADER,FOOTER,ADDRESS";

/// The page's text blocks, marked (`data-n0te-say` = number) and handed over as JSON
/// `[[number, text, from, to], …]` (from/to: the part to read, UTF-16 places in the text):
/// `(0)` the reader page's article with its title, else the page's main part (not its
/// navigation, header, footer, side bars); `(1)` what is selected. A function of its own in the
/// page each time (the walk over the text is the same in [`mark_script`]).
pub const BLOCKS_JS: &str = r#"(function(sel){var d=document,B='BLOCKS',MAX=MAXTEXT,MB=MAXBLOCKS;
var old=d.querySelectorAll('[data-n0te-say]');for(var k=0;k<old.length;k++)old[k].removeAttribute('data-n0te-say');
var hl=d.querySelector('div[data-n0te-say-hl]');if(hl)hl.remove();
var reader=d.documentElement&&d.documentElement.getAttribute('data-n0te-reader')==='1';
var root=reader?(d.querySelector('main.n0te-reader')||d.body):(d.querySelector('main,[role=main],article')||d.body);if(!root)return '[]';
var r=null;if(sel){var s=window.getSelection();if(!s||!s.rangeCount||s.isCollapsed)return '[]';r=s.getRangeAt(0);root=d.body;}
function block(n){var p=n.parentElement;while(p&&p!==root&&!p.matches(B))p=p.parentElement;return p||root;}
function ok(n){for(var p=n.parentElement;p;p=p.parentElement){OKRULES if(p===root)break;}var e=n.parentElement;return !!e&&e.getClientRects().length>0;}
var tw=d.createTreeWalker(root,NodeFilter.SHOW_TEXT,null),n,out=[],map=new Map(),total=0;
while((n=tw.nextNode())&&total<MAX){if(!n.data||!ok(n))continue;var b=block(n),e=map.get(b);
if(!e){if(out.length>=MB)break;e=[out.length,'',-1,0];map.set(b,e);out.push(e);b.setAttribute('data-n0te-say',String(e[0]));}
var at=e[1].length;e[1]+=n.data;total+=n.data.length;if(r&&!r.intersectsNode(n))continue;
var from=0,to=n.data.length;if(r){if(n===r.startContainer)from=r.startOffset;if(n===r.endContainer)to=r.endOffset;}
if(e[2]<0)e[2]=at+from;e[3]=at+to;}
return JSON.stringify(out.filter(function(e){return e[2]>=0&&/\S/.test(e[1].slice(e[2],e[3]));}));})"#;

/// Which text isn't read (the same in [`BLOCKS_JS`] and [`MARK_JS`], for each element `p` above a
/// text node): scripts, controls, n0te's own layers, hidden parts; on a reader page its site
/// line, details and source; elsewhere (unless selected) navigation, side bars, forms, headers
/// and footers.
const OK_RULES: &str = "if(/^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|SVG|MATH|BUTTON|SELECT|TEXTAREA|OPTION|IFRAME|CANVAS)$/i.test(p.tagName)||p.hasAttribute('data-n0te-say-hl')||p.hasAttribute('data-n0te-marks')||p.getAttribute('aria-hidden')==='true')return false;\
if(reader&&p.classList&&(p.classList.contains('n0te-site')||p.classList.contains('n0te-meta')||p.classList.contains('n0te-source')))return false;\
if(!reader&&!sel&&(/^(NAV|ASIDE|FORM|HEADER|FOOTER)$/.test(p.tagName)||/^(navigation|complementary|search)$/.test(p.getAttribute('role')||'')))return false;";

/// The script that marks the page's text blocks and hands them over ([`BLOCKS_JS`]): the whole
/// (reader article, main part) or what is selected.
pub fn blocks_script(selection: bool) -> String {
    format!("{}({})", blocks_js(), u8::from(selection))
}

fn blocks_js() -> String {
    BLOCKS_JS.replace("'BLOCKS'", &format!("'{BLOCKS}'")).replace("MAXTEXT", &MAX_TEXT.to_string()).replace("MAXBLOCKS", &MAX_BLOCKS.to_string()).replace("OKRULES", OK_RULES)
}

/// Marks part `from`..`to` (UTF-16 places) of block `block` in the page and scrolls it into view
/// when it is out of it (`scroll`); a block below 0 takes the mark away. The same walk over the
/// block's text as [`BLOCKS_JS`]'s (`sel`: as it was for a selection).
pub const MARK_JS: &str = r#"(function(i,s,e,scroll,sel){var d=document,w=window,B='BLOCKS';
var L=d.querySelector('div[data-n0te-say-hl]');if(!L){L=d.createElement('div');L.setAttribute('data-n0te-say-hl','1');L.setAttribute('aria-hidden','true');
L.style.cssText='position:absolute;left:0;top:0;width:0;height:0;overflow:visible;pointer-events:none;z-index:2147483646;margin:0;padding:0;border:0;background:none;transform:none';(d.documentElement||d.body).appendChild(L);}
while(L.firstChild)L.removeChild(L.firstChild);if(i<0)return 0;
var b=d.querySelector('[data-n0te-say="'+i+'"]');if(!b)return 0;
var reader=d.documentElement&&d.documentElement.getAttribute('data-n0te-reader')==='1';
function block(n){var p=n.parentElement;while(p&&p!==b&&!p.matches(B))p=p.parentElement;return p;}
function ok(n){for(var p=n.parentElement;p&&p!==b;p=p.parentElement){OKRULES}var e=n.parentElement;return !!e&&e.getClientRects().length>0;}
var tw=d.createTreeWalker(b,NodeFilter.SHOW_TEXT,null),n,pos=0,g=d.createRange(),on=false;
while((n=tw.nextNode())){if(!n.data||block(n)!==b||!ok(n))continue;var len=n.data.length;
if(!on&&s<=pos+len){g.setStart(n,Math.max(0,s-pos));on=true;}if(on&&e<=pos+len){g.setEnd(n,Math.max(0,e-pos));break;}pos+=len;}
if(!on)return 0;var rs=g.getClientRects(),x=w.scrollX,y=w.scrollY,c=reader?'rgba(255,200,0,.34)':'rgba(255,214,10,.42)';
for(var k=0;k<rs.length&&k<80;k++){var q=rs[k];if(q.width<1||q.height<1)continue;var m=d.createElement('div');
m.style.cssText='position:absolute;left:'+(q.left+x-2)+'px;top:'+(q.top+y-1)+'px;width:'+(q.width+4)+'px;height:'+(q.height+2)+'px;background:'+c+';border-radius:4px;margin:0;padding:0;border:0';L.appendChild(m);}
if(scroll){var f=g.getBoundingClientRect(),vh=w.innerHeight||600;if(f.top<vh*0.1||f.bottom>vh*0.82){w.scrollTo({top:Math.max(0,y+f.top-vh*0.3),behavior:'smooth'});}}
return 1;})"#;

/// The script that marks sentence `s` (or nothing: None) in the page and brings it into view
/// (`selection`: the sentences came from what was selected).
pub fn mark_script(s: Option<&Sentence>, selection: bool) -> String {
    let js = MARK_JS.replace("'BLOCKS'", &format!("'{BLOCKS}'")).replace("OKRULES", OK_RULES);
    match s {
        Some(s) => format!("{js}({},{},{},1,{})", s.block, s.start, s.end, u8::from(selection)),
        None => format!("{js}(-1,0,0,0,0)"),
    }
}

/// The script that takes the mark and the blocks' numbers off the page.
pub fn clear_script() -> String {
    "(function(){var d=document,h=d.querySelector('div[data-n0te-say-hl]');if(h)h.remove();var o=d.querySelectorAll('[data-n0te-say]');for(var k=0;k<o.length;k++)o[k].removeAttribute('data-n0te-say');return 0;})()".into()
}

/// A sentence to read: block, its place there (UTF-16), and its words as spoken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sentence {
    pub block: u32,
    pub start: u32,
    pub end: u32,
    pub text: String,
}

/// [`BLOCKS_JS`]'s answer cut into sentences, in order (nothing when it isn't one).
pub fn plan(answer: &str) -> Vec<Sentence> {
    let Ok(blocks) = serde_json::from_str::<Vec<(u32, String, i64, i64)>>(&crate::reader::answer_text(answer)) else { return Vec::new() };
    let mut out = Vec::new();
    for (block, text, from, to) in blocks.into_iter().take(MAX_BLOCKS) {
        let units: Vec<u16> = text.encode_utf16().collect();
        let (from, to) = (from.clamp(0, units.len() as i64) as usize, to.clamp(0, units.len() as i64) as usize);
        if from >= to {
            continue;
        }
        let part = String::from_utf16_lossy(&units[from..to]);
        let pu: Vec<u16> = part.encode_utf16().collect();
        for (s, e) in sentences(&part) {
            let said = spoken(&String::from_utf16_lossy(&pu[s..e]));
            if said.chars().any(char::is_alphanumeric) {
                out.push(Sentence { block, start: (from + s) as u32, end: (from + e) as u32, text: said });
            }
        }
    }
    out
}

/// Text as a voice gets it: spaces collapsed, soft hyphens and invisible marks out.
pub fn spoken(s: &str) -> String {
    let clean: String = s.chars().filter(|c| !matches!(c, '\u{ad}' | '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}')).collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Words after which a full stop doesn't end the sentence (German and English, lower case,
/// without their stop).
const ABBREVIATIONS: &[&str] = &[
    "z", "b", "d", "h", "u", "a", "bzw", "ca", "dr", "prof", "hr", "fr", "nr", "s", "vgl", "usw", "etc", "evtl", "ggf", "inkl", "max", "min", "mio", "mrd", "bspw", "sog", "str", "tel", "zb", "dh", "ua", "o", "ä", "v", "chr", "jh", "jhd", "e", "g", "i", "mr", "mrs", "ms", "st", "vs", "jr", "sr", "no", "fig", "abb", "kap", "bd", "hg", "hrsg", "aufl", "jan", "feb", "mär", "apr", "jun", "jul", "aug", "sep", "sept", "okt", "oct", "nov", "dez", "dec", "mo", "di", "mi", "do", "sa", "so", "ff", "al",
];

/// Where `text`'s sentences are: (start, end) as UTF-16 places, spaces around them left out.
/// A sentence ends after `.` `!` `?` `…` (and quotes or brackets after them) before a space and
/// a capital, a digit or a quote — not after a known abbreviation, an initial or a number with
/// a stop ("3. Mai") — and at a blank line; one longer than [`MAX_SENTENCE`] is cut at a comma
/// or a space.
pub fn sentences(text: &str) -> Vec<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    // UTF-16 place of each char (and the end).
    let mut at = Vec::with_capacity(chars.len() + 1);
    let mut u = 0usize;
    for c in &chars {
        at.push(u);
        u += c.len_utf16();
    }
    at.push(u);
    let mut cuts: Vec<usize> = Vec::new(); // char indices where a sentence ends (exclusive)
    let n = chars.len();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        // A blank line.
        if c == '\n' {
            let mut j = i + 1;
            while j < n && chars[j] != '\n' && chars[j].is_whitespace() {
                j += 1;
            }
            if j < n && chars[j] == '\n' {
                cuts.push(i);
                i = j + 1;
                continue;
            }
        }
        if matches!(c, '.' | '!' | '?' | '…' | '。' | '！' | '？') {
            let mut j = i + 1;
            while j < n && matches!(chars[j], '.' | '!' | '?' | '…') {
                j += 1;
            }
            while j < n && matches!(chars[j], '"' | '\'' | '”' | '’' | '»' | '«' | '“' | ')' | ']' | '›') {
                j += 1;
            }
            let end = j;
            let mut k = j;
            while k < n && chars[k].is_whitespace() {
                k += 1;
            }
            let cjk = matches!(c, '。' | '！' | '？');
            let next_ok = k >= n || cjk || (k > end && (chars[k].is_uppercase() || chars[k].is_ascii_digit() || matches!(chars[k], '"' | '„' | '“' | '«' | '»' | '‚' | '‘' | '(' | '[' | '¿' | '¡' | '-' | '–')));
            if next_ok && !(c == '.' && j == i + 1 && no_stop(&chars, i)) {
                cuts.push(end);
                i = k.max(i + 1);
                continue;
            }
        }
        i += 1;
    }
    cuts.push(n);
    // From the cuts to sentences (spaces trimmed), long ones split.
    let mut out = Vec::new();
    let mut from = 0;
    for cut in cuts {
        let (mut s, mut e) = (from, cut.min(n));
        from = cut;
        while s < e && chars[s].is_whitespace() {
            s += 1;
        }
        while e > s && chars[e - 1].is_whitespace() {
            e -= 1;
        }
        while e - s > MAX_SENTENCE {
            let window = &chars[s..s + MAX_SENTENCE];
            let cut = window.iter().rposition(|c| matches!(c, ',' | ';' | ':' | '–' | '—')).filter(|p| *p > MAX_SENTENCE / 3).map(|p| p + 1).or_else(|| window.iter().rposition(|c| c.is_whitespace()).filter(|p| *p > MAX_SENTENCE / 3)).unwrap_or(MAX_SENTENCE);
            let mut ce = s + cut;
            while ce > s && chars[ce - 1].is_whitespace() {
                ce -= 1;
            }
            out.push((at[s], at[ce]));
            s += cut;
            while s < e && chars[s].is_whitespace() {
                s += 1;
            }
        }
        if e > s {
            out.push((at[s], at[e]));
        }
    }
    out
}

/// Whether the full stop at `i` belongs to the word before it: an abbreviation, an initial or a
/// short number ("3. Mai", "z. B.").
fn no_stop(chars: &[char], i: usize) -> bool {
    let mut s = i;
    while s > 0 && chars[s - 1].is_alphanumeric() {
        s -= 1;
    }
    if s == i {
        return false;
    }
    let word: String = chars[s..i].iter().collect::<String>().to_lowercase();
    if word.chars().all(|c| c.is_ascii_digit()) {
        return word.len() <= 3;
    }
    word.chars().count() == 1 || ABBREVIATIONS.contains(&word.as_str())
}

/// The language to read in: the page's (its main part, "de"), else what the text looks like,
/// else `fallback`.
pub fn voice_lang(page_lang: &str, text: &str, fallback: &str) -> String {
    let p = crate::reader::primary_lang(page_lang);
    if !p.is_empty() {
        return p;
    }
    crate::lookup::guess_lang(text).map(str::to_string).unwrap_or_else(|| crate::reader::primary_lang(fallback)).to_string()
}

/// A speed for the voice: one of [`SPEEDS`] (the nearest; 1.0 for nonsense).
pub fn speed(v: f32) -> f32 {
    if !v.is_finite() {
        return 1.0;
    }
    SPEEDS.into_iter().min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs())).unwrap_or(1.0)
}

/// The next speed after `v` (back to the first after the last).
pub fn next_speed(v: f32) -> f32 {
    let v = speed(v);
    let i = SPEEDS.iter().position(|s| *s == v).unwrap_or(1);
    SPEEDS[(i + 1) % SPEEDS.len()]
}

/// "1,25×" / "1.25×".
pub fn speed_label(v: f32, english: bool) -> String {
    let s = format!("{}", speed(v));
    let s = if english { s } else { s.replace('.', ",") };
    format!("{s}×")
}

// --- the web engines' own voices (desktop, iPad) -------------------------------------------------

/// Speaks `text` with the page's `speechSynthesis` (what was being said stops): in `lang`, at
/// `rate`, with the voice named `voice` if it has one (else one for the language, the device's
/// own first). Its answer: how many voices there are (-1: no speech at all).
pub fn say_script(text: &str, lang: &str, rate: f32, voice: &str) -> String {
    let j = js_string;
    format!(
        "(function(t,l,r,v){{var s=window.speechSynthesis;if(!s||typeof SpeechSynthesisUtterance==='undefined')return -1;s.cancel();var vs=s.getVoices()||[];if(!vs.length)return 0;\
var u=new SpeechSynthesisUtterance(t);u.lang=l;u.rate=r;var p=null,i;for(i=0;i<vs.length;i++){{if(v&&vs[i].name===v){{p=vs[i];break;}}}}\
if(!p){{for(i=0;i<vs.length;i++){{var x=(vs[i].lang||'').toLowerCase().replace('_','-');if(x===l||x.indexOf(l+'-')===0){{if(!p||(vs[i].localService&&!p.localService))p=vs[i];}}}}}}\
if(p)u.voice=p;s.speak(u);return vs.length;}})({},{},{},{})",
        j(text),
        j(&crate::reader::primary_lang(lang)),
        speed(rate),
        j(voice)
    )
}

/// `s` as a JavaScript string (JSON, and the line separators escaped too): data, never code.
pub fn js_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()).replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}

/// The page's voice is still speaking (1), done (0), there is no speech (-1).
pub const SPEAKING_JS: &str = "(function(){var s=window.speechSynthesis;return s?((s.speaking||s.pending)?1:0):-1;})()";
/// Stops the page's voice.
pub const HUSH_JS: &str = "(function(){var s=window.speechSynthesis;if(s)s.cancel();return 0;})()";
/// The page's voices: JSON `[[name, lang, own], …]` (own: on the device).
pub const VOICES_JS: &str = "(function(){var s=window.speechSynthesis;if(!s)return '[]';return JSON.stringify((s.getVoices()||[]).slice(0,300).map(function(v){return [String(v.name).slice(0,100),String(v.lang).slice(0,35),v.localService?1:0];}));})()";

/// A voice the engine offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voice {
    pub name: String,
    pub lang: String,
    /// On the device (not sent to a server to be spoken).
    pub local: bool,
}

/// [`VOICES_JS`]'s answer.
pub fn parse_voices(answer: &str) -> Vec<Voice> {
    #[derive(Deserialize)]
    struct V(String, String, u8);
    serde_json::from_str::<Vec<V>>(&crate::reader::answer_text(answer))
        .unwrap_or_default()
        .into_iter()
        .take(300)
        .map(|V(name, lang, own)| Voice { name: name.chars().take(100).collect(), lang: crate::reader::lang_tag(&lang), local: own == 1 })
        .collect()
}

/// The voices for language `lang` ("de"), the device's own first.
pub fn voices_for(all: &[Voice], lang: &str) -> Vec<Voice> {
    let p = crate::reader::primary_lang(lang);
    let mut v: Vec<Voice> = all.iter().filter(|v| crate::reader::primary_lang(&v.lang) == p).cloned().collect();
    v.sort_by_key(|v| !v.local);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut<'a>(t: &'a str) -> Vec<&'a str> {
        let u: Vec<u16> = t.encode_utf16().collect();
        sentences(t).into_iter().map(|(s, e)| String::from_utf16(&u[s..e]).unwrap()).map(|s| &*Box::leak(s.into_boxed_str())).collect()
    }

    #[test]
    fn sentences_end_where_people_hear_them_end() {
        assert_eq!(cut("Das ist gut. Und das auch! Wirklich? Ja."), ["Das ist gut.", "Und das auch!", "Wirklich?", "Ja."]);
        assert_eq!(cut("Am 3. Mai kam z. B. Dr. Müller, d.h. er war da. Dann ging er."), ["Am 3. Mai kam z. B. Dr. Müller, d.h. er war da.", "Dann ging er."]);
        assert_eq!(cut("J. R. R. Tolkien schrieb. „Hallo“, sagte sie. Gut."), ["J. R. R. Tolkien schrieb.", "„Hallo“, sagte sie.", "Gut."]);
        assert_eq!(cut("He said \"Stop.\" Then he left... And so on."), ["He said \"Stop.\"", "Then he left...", "And so on."]);
        assert_eq!(cut("Version 2.5 ist da. 2024 war gut."), ["Version 2.5 ist da.", "2024 war gut."]);
        assert_eq!(cut("eins\n\nzwei\nnoch zwei"), ["eins", "zwei\nnoch zwei"]);
        assert_eq!(cut("   "), Vec::<&str>::new());
        assert_eq!(cut("ohne Punkt am Ende"), ["ohne Punkt am Ende"]);
        assert_eq!(cut("你好。再见！"), ["你好。", "再见！"]);
    }

    #[test]
    fn places_are_utf16_as_the_page_counts() {
        let t = "😀 Eins. Zwei.";
        assert_eq!(sentences(t), [(0, 8), (9, 14)], "the emoji is two units");
        let long = format!("{}, {}.", "wort ".repeat(60), "mehr ".repeat(60));
        let s = sentences(&long);
        assert!(s.len() >= 2 && s.iter().all(|(a, b)| b - a <= MAX_SENTENCE), "{s:?}");
        assert!(long.encode_utf16().collect::<Vec<_>>()[s[0].0..s[0].1].ends_with(&[b',' as u16]), "cut at the comma");
        let nospace = "x".repeat(1000);
        assert!(sentences(&nospace).iter().all(|(a, b)| b - a <= MAX_SENTENCE));
    }

    #[test]
    fn a_page_answer_becomes_sentences_to_read() {
        // Block 0 whole, block 3 only from place 5 (a selection), block 4 only spaces.
        let answer = serde_json::json!([[0, "Titel", 0, 5], [3, "Erst. Dann der Rest. Ende hier", 5, 20], [4, "   ", 0, 3], [7, "x", 9, 1]]).to_string();
        let p = plan(&serde_json::to_string(&answer).unwrap());
        assert_eq!(p, vec![
            Sentence { block: 0, start: 0, end: 5, text: "Titel".into() },
            Sentence { block: 3, start: 6, end: 20, text: "Dann der Rest.".into() },
        ]);
        assert!(plan("nonsense").is_empty() && plan("[]").is_empty() && plan("[[1]]").is_empty());
        assert_eq!(spoken("Ab\u{ad}satz  mit\n\tRaum\u{200b}"), "Absatz mit Raum");
    }

    #[test]
    fn the_scripts_take_numbers_and_json_only() {
        let m = mark_script(Some(&Sentence { block: 4, start: 10, end: 22, text: "x".into() }), false);
        assert!(m.ends_with("(4,10,22,1,0)") && m.contains("data-n0te-say-hl") && !m.contains("'BLOCKS'"), "{}", &m[m.len() - 40..]);
        assert!(mark_script(None, true).ends_with("(-1,0,0,0,0)"));
        let b = blocks_script(true);
        assert!(b.ends_with("})(1)") && b.contains(BLOCKS) && b.contains("400000"));
        let s = say_script("Er sagte \"</script>\" und ging.\u{2028}", "de-DE", 1.3, "Anna");
        assert!(s.ends_with(r#"})("Er sagte \"</script>\" und ging.\u2028","de",1.25,"Anna")"#), "{s}");
        assert!(!b.contains("OKRULES") && !m.contains("OKRULES"));
    }

    #[test]
    fn speeds_languages_and_voices() {
        assert_eq!(speed(1.1), 1.0);
        assert_eq!(speed(9.0), 2.0);
        assert_eq!(speed(f32::NAN), 1.0);
        assert_eq!(next_speed(2.0), 0.75);
        assert_eq!(next_speed(1.0), 1.25);
        assert_eq!(speed_label(1.25, false), "1,25×");
        assert_eq!(speed_label(1.0, true), "1×");
        assert_eq!(voice_lang("en-GB", "egal", "de"), "en");
        assert_eq!(voice_lang("", "The cat is on the table and the dog is in the garden with the children.", "de"), "en");
        assert_eq!(voice_lang("", "xyz", "de-DE"), "de");
        let v = parse_voices(r#""[[\"Anna\",\"de-DE\",0],[\"Lokal\",\"de_AT\",1],[\"Tom\",\"en-US\",1]]""#);
        assert_eq!(v.len(), 3);
        let de = voices_for(&v, "de");
        assert_eq!(de.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(), ["Lokal", "Anna"]);
        assert!(parse_voices("broken").is_empty());
    }
}
