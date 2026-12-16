//! A video's transcript ("Transkript daneben") and chapters from what pages and downloads give
//! us: WebVTT and SRT files, YouTube's caption formats (JSON3, the XML ones), a page's text
//! tracks, a video's description. All of it is untrusted: read leniently, limited in size, never
//! more than [`MAX_CUES`] cues of at most [`MAX_CUE_TEXT`] characters, times checked.

use super::{Chapter, MAX_TIME};

/// The largest caption file read (bytes; the rest is ignored).
pub const MAX_INPUT: usize = 8 << 20;
/// At most this many cues.
pub const MAX_CUES: usize = 20_000;
/// A cue's text is cut after this many characters.
pub const MAX_CUE_TEXT: usize = 1000;

/// One caption: from `start` to `end` (s), its text (plain, lines joined by "\n").
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

fn cut(s: &str) -> &str {
    if s.len() <= MAX_INPUT {
        return s;
    }
    let mut end = MAX_INPUT;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// "01:02:03.456", "02:03.456", "00:01,000" (SRT) → s.
fn vtt_time(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let mut t = 0.0;
    for (i, p) in parts.iter().enumerate() {
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return None;
        }
        let v: f64 = p.parse().ok()?;
        if i > 0 && v >= 60.0 {
            return None;
        }
        t = t * 60.0 + v;
    }
    (t.is_finite() && t <= MAX_TIME).then_some(t)
}

/// HTML entities pages and caption files use, the usual few and numeric ones.
pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        let end = after.find(';').filter(|e| *e <= 10);
        let Some(end) = end else {
            out.push('&');
            rest = &after[1..];
            continue;
        };
        let name = &after[1..end];
        let ch = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16).ok().and_then(char::from_u32),
            n if n.starts_with('#') => n[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &after[end + 1..];
            }
            None => {
                out.push('&');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A cue's text without markup (`<c>`, `<v Name>`, `<00:00:01.000>`, `<b>` …), entities read,
/// spaces tidied, control characters gone, cut to [`MAX_CUE_TEXT`].
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if in_tag => {}
            _ => out.push(c),
        }
    }
    let out = unescape(&out);
    let lines: Vec<String> = out
        .lines()
        .map(|l| l.chars().filter(|c| !c.is_control()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect();
    lines.join("\n").chars().take(MAX_CUE_TEXT).collect()
}

/// WebVTT or SRT.
pub fn parse_vtt(s: &str) -> Vec<Cue> {
    let s = cut(s).replace("\r\n", "\n").replace('\r', "\n");
    let mut out = Vec::new();
    let mut lines = s.lines().peekable();
    while let Some(line) = lines.next() {
        if out.len() >= MAX_CUES {
            break;
        }
        let Some((a, b)) = line.split_once("-->") else { continue };
        let b = b.split_whitespace().next().unwrap_or("");
        let (Some(start), Some(end)) = (vtt_time(a), vtt_time(b)) else { continue };
        let mut text = String::new();
        while let Some(l) = lines.peek() {
            if l.trim().is_empty() || l.contains("-->") {
                break;
            }
            if text.len() < MAX_CUE_TEXT * 2 {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(l);
            }
            lines.next();
        }
        let text = plain(&text);
        if !text.is_empty() && end >= start {
            out.push(Cue { start, end, text });
        }
    }
    out
}

/// YouTube's JSON3 (`{"events":[{"tStartMs":…,"dDurationMs":…,"segs":[{"utf8":…}]}]}`).
pub fn parse_json3(s: &str) -> Vec<Cue> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(cut(s)) else { return Vec::new() };
    let Some(events) = v.get("events").and_then(|e| e.as_array()) else { return Vec::new() };
    let mut out = Vec::new();
    for e in events.iter().take(MAX_CUES * 2) {
        if out.len() >= MAX_CUES {
            break;
        }
        let ms = |k: &str| e.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite() && *x >= 0.0);
        let Some(start) = ms("tStartMs") else { continue };
        let dur = ms("dDurationMs").unwrap_or(0.0);
        let Some(segs) = e.get("segs").and_then(|x| x.as_array()) else { continue };
        let mut text = String::new();
        for seg in segs.iter().take(500) {
            if let Some(t) = seg.get("utf8").and_then(|x| x.as_str()) {
                text.push_str(t);
            }
            if text.len() > MAX_CUE_TEXT * 2 {
                break;
            }
        }
        let text = plain(&text);
        let (start, end) = (start / 1000.0, (start + dur) / 1000.0);
        if !text.is_empty() && start <= MAX_TIME {
            out.push(Cue { start, end: end.min(MAX_TIME), text });
        }
    }
    out
}

/// The value of attribute `name` in a tag's text (`start="1.5"`).
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(i) = rest.find(name) {
        let before_ok = i == 0 || rest.as_bytes()[i - 1].is_ascii_whitespace();
        let after = &rest[i + name.len()..];
        if before_ok && let Some(v) = after.strip_prefix("=\"") {
            return v.split('"').next();
        }
        rest = &rest[i + name.len()..];
    }
    None
}

/// YouTube's XML formats: `<text start="1.2" dur="3.4">…</text>` (srv1) and
/// `<p t="1200" d="3400">…</p>` (srv3, ms).
pub fn parse_xml(s: &str) -> Vec<Cue> {
    let s = cut(s);
    let mut out = Vec::new();
    for (open, close, ms) in [("<text", "</text>", false), ("<p ", "</p>", true)] {
        let mut rest = s;
        while let Some(i) = rest.find(open) {
            if out.len() >= MAX_CUES {
                break;
            }
            let after = &rest[i..];
            let Some(gt) = after.find('>') else { break };
            let tag = &after[..gt];
            let body_end = after.find(close).unwrap_or(after.len());
            let body = if body_end > gt { &after[gt + 1..body_end] } else { "" };
            let (k_start, k_dur) = if ms { ("t", "d") } else { ("start", "dur") };
            let num = |k: &str| attr(tag, k).and_then(|v| v.parse::<f64>().ok()).filter(|x| x.is_finite() && *x >= 0.0);
            if let Some(start) = num(k_start) {
                let dur = num(k_dur).unwrap_or(0.0);
                let f = if ms { 1000.0 } else { 1.0 };
                // srv1 escapes twice (&amp;#39;).
                let text = plain(&unescape(body));
                if !text.is_empty() && start / f <= MAX_TIME {
                    out.push(Cue { start: start / f, end: ((start + dur) / f).min(MAX_TIME), text });
                }
            }
            rest = &after[gt.max(1)..];
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}

/// Whatever caption format `s` is in.
pub fn parse_any(s: &str) -> Vec<Cue> {
    let t = s.trim_start_matches('\u{feff}').trim_start();
    let cues = if t.starts_with('{') {
        parse_json3(t)
    } else if t.starts_with('<') {
        parse_xml(t)
    } else {
        parse_vtt(t)
    };
    tidy(cues)
}

/// Cues as kept: by time, the rolling repeats of automatic captions (each cue repeating the line
/// before it) taken out, none longer than a minute past its next one.
pub fn tidy(mut cues: Vec<Cue>) -> Vec<Cue> {
    cues.retain(|c| c.start.is_finite() && c.end.is_finite() && c.start >= 0.0 && c.start <= MAX_TIME);
    cues.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut out: Vec<Cue> = Vec::with_capacity(cues.len());
    let mut prev_lines: Vec<String> = Vec::new();
    for c in cues {
        let lines: Vec<String> = c.text.lines().map(str::to_string).collect();
        let fresh: Vec<&String> = lines.iter().filter(|l| !prev_lines.contains(l)).collect();
        if fresh.is_empty() {
            if let Some(last) = out.last_mut() {
                last.end = last.end.max(c.end);
            }
            prev_lines = lines;
            continue;
        }
        let text = fresh.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n");
        prev_lines = lines;
        out.push(Cue { start: c.start, end: c.end.max(c.start), text });
    }
    for i in 1..out.len() {
        let next = out[i].start;
        let c = &mut out[i - 1];
        if c.end > next + 60.0 || c.end <= c.start {
            c.end = next.max(c.start);
        }
    }
    out.truncate(MAX_CUES);
    out
}

/// The cue showing at `t` (the last one started), if any.
pub fn cue_at(cues: &[Cue], t: f64) -> Option<usize> {
    let i = cues.partition_point(|c| c.start <= t + 0.001);
    i.checked_sub(1)
}

/// The cues holding every word of `query` (any case), in order.
pub fn find(cues: &[Cue], query: &str) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    cues.iter().enumerate().filter(|(_, c)| {
        let t = c.text.to_lowercase();
        words.iter().all(|w| t.contains(w.as_str()))
    }).map(|(i, _)| i).collect()
}

/// Cues `picked` as a quote for the notes: their text joined into running text, the time of
/// the first ("„…“ (12:34)").
pub fn quote(cues: &[Cue], picked: &[usize]) -> Option<(f64, String)> {
    let mut idx: Vec<usize> = picked.iter().copied().filter(|i| *i < cues.len()).collect();
    idx.sort_unstable();
    idx.dedup();
    let first = *idx.first()?;
    let text = idx.iter().map(|i| cues[*i].text.replace('\n', " ")).collect::<Vec<_>>().join(" ");
    Some((cues[first].start, text))
}

/// A transcript as the blob kept for a video: JSON `{"v":1,"lang":…,"cues":[[start,end,text]…]}`.
pub fn encode(lang: &str, cues: &[Cue]) -> String {
    let list: Vec<serde_json::Value> = cues.iter().take(MAX_CUES).map(|c| serde_json::json!([(c.start * 1000.0).round() / 1000.0, (c.end * 1000.0).round() / 1000.0, c.text])).collect();
    serde_json::json!({ "v": 1, "lang": lang.chars().take(20).collect::<String>(), "cues": list }).to_string()
}

/// A kept transcript (its language and cues); nothing for anything else.
pub fn decode(s: &str) -> (String, Vec<Cue>) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(cut(s)) else { return (String::new(), Vec::new()) };
    let lang = v.get("lang").and_then(|l| l.as_str()).unwrap_or("").chars().take(20).collect();
    let cues = v
        .get("cues")
        .and_then(|c| c.as_array())
        .map(|a| {
            a.iter()
                .take(MAX_CUES)
                .filter_map(|c| {
                    let c = c.as_array()?;
                    let start = c.first()?.as_f64()?;
                    let end = c.get(1)?.as_f64()?;
                    let text = plain(c.get(2)?.as_str()?);
                    (start.is_finite() && end.is_finite() && (0.0..=MAX_TIME).contains(&start) && !text.is_empty()).then(|| Cue { start, end: end.clamp(start, MAX_TIME), text })
                })
                .collect()
        })
        .unwrap_or_default();
    (lang, cues)
}

// --- chapters --------------------------------------------------------------------------------

/// A time at the start of `s` ("0:00", "(1:02:03)", "[12:34]"): the time and the rest.
fn leading_time(s: &str) -> Option<(f64, &str)> {
    let t = s.trim_start_matches(|c: char| c.is_whitespace() || "([-•·▶►*".contains(c));
    let end = t.find(|c: char| !(c.is_ascii_digit() || c == ':')).unwrap_or(t.len());
    let stamp = &t[..end];
    if !stamp.contains(':') || stamp.starts_with(':') || stamp.ends_with(':') {
        return None;
    }
    Some((super::parse_time(stamp)?, &t[end..]))
}

/// Chapters from a video's description: lines starting with a time ("0:00 Einleitung",
/// "1:02:03 - Teil 2", "(12:34) Fazit"), as YouTube reads them: at least three, ascending.
/// `duration` (when known) drops what lies past the end.
pub fn chapters_from_description(desc: &str, duration: f64) -> Vec<Chapter> {
    let mut out: Vec<Chapter> = Vec::new();
    for line in desc.lines().take(2000) {
        let line = line.trim();
        let Some((t, rest)) = leading_time(line) else { continue };
        let title = rest.trim_start_matches(|c: char| c.is_whitespace() || ")]-–—:|•·.".contains(c)).trim();
        if title.is_empty() {
            continue;
        }
        if out.last().is_some_and(|l| t <= l.t) {
            // Not ascending: a list of something else (or a second list); keep the first run.
            if out.len() >= 3 {
                break;
            }
            out.clear();
        }
        out.push(Chapter { t, title: title.chars().take(200).collect() });
    }
    if out.len() < 3 {
        return Vec::new();
    }
    super::tidy_chapters(out, duration)
}

/// Chapters from cues of a chapters track (`<track kind="chapters">`, a downloaded file).
pub fn chapters_from_cues(cues: &[Cue]) -> Vec<Chapter> {
    super::tidy_chapters(cues.iter().map(|c| Chapter { t: c.start, title: c.text.replace('\n', " ") }).collect(), 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vtt_and_srt_are_read_with_their_markup_gone() {
        let vtt = "WEBVTT\nKind: captions\n\n1\n00:00:01.000 --> 00:00:03.500 align:start\n<v Anna>Hallo &amp; <b>willkommen</b>\n\n00:01:02.250 --> 00:01:04.000\nZweite<00:01:03.000><c> Zeile</c>\n\nbroken --> line\nignored\n";
        let c = parse_vtt(vtt);
        assert_eq!(c.len(), 2, "{c:?}");
        assert_eq!((c[0].start, c[0].end, c[0].text.as_str()), (1.0, 3.5, "Hallo & willkommen"));
        assert_eq!((c[1].start, c[1].text.as_str()), (62.25, "Zweite Zeile"));
        let srt = "1\r\n00:00:01,000 --> 00:00:02,000\r\nEins\r\n\r\n2\r\n01:00:00,500 --> 01:00:01,000\r\nZwei\r\nzeilig\r\n";
        let c = parse_any(srt);
        assert_eq!(c.len(), 2);
        assert_eq!((c[1].start, c[1].text.as_str()), (3600.5, "Zwei\nzeilig"));
    }

    #[test]
    fn youtube_formats_are_read() {
        let j = r#"{"wireMagic":"pb3","events":[{"tStartMs":0,"dDurationMs":2000,"segs":[{"utf8":"Guten "},{"utf8":"Morgen"}]},{"tStartMs":2000,"aAppend":1,"segs":[{"utf8":"\n"}]},{"tStartMs":61500,"dDurationMs":1000,"segs":[{"utf8":"&lt;Ende&gt;"}]}]}"#;
        let c = parse_any(j);
        assert_eq!(c.len(), 2, "{c:?}");
        assert_eq!((c[0].start, c[0].end, c[0].text.as_str()), (0.0, 2.0, "Guten Morgen"));
        assert_eq!((c[1].start, c[1].text.as_str()), (61.5, "<Ende>"));
        let srv1 = r#"<?xml version="1.0"?><transcript><text start="1.5" dur="2">It&amp;#39;s fine</text><text start="4" dur="1">Next</text></transcript>"#;
        let c = parse_any(srv1);
        assert_eq!(c.iter().map(|c| (c.start, c.text.as_str())).collect::<Vec<_>>(), vec![(1.5, "It's fine"), (4.0, "Next")]);
        let srv3 = r#"<timedtext format="3"><body><p t="1000" d="1500">Eins <s>und</s></p><p t="3000" d="500">Zwei</p></body></timedtext>"#;
        let c = parse_any(srv3);
        assert_eq!(c.iter().map(|c| (c.start, c.end, c.text.as_str())).collect::<Vec<_>>(), vec![(1.0, 2.5, "Eins und"), (3.0, 3.5, "Zwei")]);
    }

    #[test]
    fn rolling_automatic_captions_lose_their_repeats() {
        let vtt = "WEBVTT\n\n00:00:00.000 --> 00:00:02.000\nerste Zeile\n\n00:00:02.000 --> 00:00:02.010\nerste Zeile\n\n00:00:02.010 --> 00:00:04.000\nerste Zeile\nzweite Zeile\n\n00:00:04.000 --> 00:00:06.000\nzweite Zeile\ndritte Zeile\n";
        let c = parse_any(vtt);
        assert_eq!(c.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), vec!["erste Zeile", "zweite Zeile", "dritte Zeile"]);
        assert_eq!(c[0].end, 2.01);
    }

    #[test]
    fn hostile_input_stays_small_and_harmless() {
        assert!(parse_any("").is_empty());
        assert!(parse_any("{not json").is_empty());
        assert!(parse_any(r#"{"events":"x"}"#).is_empty());
        assert!(parse_any(r#"{"events":[{"tStartMs":-5,"segs":[{"utf8":"x"}]},{"tStartMs":1e300,"segs":[{"utf8":"y"}]}]}"#).is_empty());
        assert!(parse_any("<p t=\"abc\">x</p><text start=\"NaN\">y</text>").is_empty());
        // Huge cue text is cut; a flood of cues stops at the limit.
        let long = format!("WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n{}\n", "a".repeat(50_000));
        assert_eq!(parse_any(&long)[0].text.chars().count(), MAX_CUE_TEXT);
        let mut many = String::from("WEBVTT\n");
        for i in 0..(MAX_CUES + 50) {
            many.push_str(&format!("\n{:02}:{:02}.000 --> {:02}:{:02}.500\nc{i}\n", i / 60 % 60, i % 60, i / 60 % 60, i % 60));
        }
        assert!(parse_vtt(&many).len() <= MAX_CUES);
        // Times past two days, entities that aren't, markup that never closes.
        assert!(parse_vtt("99:00:00.000 --> 99:00:01.000\nx\n").is_empty());
        assert_eq!(plain("a &bogus; &#xZZ; <unclosed"), "a &bogus; &#xZZ;");
        assert_eq!(unescape("&#128512;&#1114112;"), "😀&#1114112;");
    }

    #[test]
    fn cues_are_found_searched_quoted_and_kept() {
        let cues = vec![Cue { start: 0.0, end: 2.0, text: "Die Ableitung".into() }, Cue { start: 2.0, end: 5.0, text: "von x hoch zwei".into() }, Cue { start: 9.0, end: 10.0, text: "ist zwei x".into() }];
        assert_eq!(cue_at(&cues, -1.0), None);
        assert_eq!(cue_at(&cues, 0.0), Some(0));
        assert_eq!(cue_at(&cues, 7.0), Some(1));
        assert_eq!(cue_at(&cues, 99.0), Some(2));
        assert_eq!(find(&cues, "ZWEI x"), vec![1, 2]);
        assert_eq!(find(&cues, "ist zwei"), vec![2]);
        assert_eq!(find(&cues, "zwei"), vec![1, 2]);
        assert!(find(&cues, "  ").is_empty());
        assert_eq!(quote(&cues, &[1, 0, 1]), Some((0.0, "Die Ableitung von x hoch zwei".into())));
        assert_eq!(quote(&cues, &[7]), None);
        let blob = encode("de", &cues);
        assert_eq!(decode(&blob), ("de".to_string(), cues.clone()));
        assert_eq!(decode("[]").1, vec![]);
        assert!(decode(r#"{"cues":[[1,"x","y"],[2,3,""],["a"]]}"#).1.is_empty());
    }

    #[test]
    fn chapters_come_from_descriptions_and_tracks() {
        let desc = "Heute: Ableitungen.\n\n0:00 Einleitung\n1:30 - Definition\n(12:05) Beispiele: Potenzen\n1:02:03 | Fazit\n\nLinks: 3:00 is not a chapter list";
        let ch = chapters_from_description(desc, 0.0);
        assert_eq!(ch.iter().map(|c| (c.t, c.title.as_str())).collect::<Vec<_>>(), vec![(0.0, "Einleitung"), (90.0, "Definition"), (725.0, "Beispiele: Potenzen"), (3723.0, "Fazit")]);
        // Past the end, too few, not ascending.
        assert_eq!(chapters_from_description(desc, 1000.0).len(), 3);
        assert!(chapters_from_description("0:00 a\n1:00 b", 0.0).is_empty());
        let mixed = chapters_from_description("5:00 x\n1:00 y\n0:00 A\n1:00 B\n2:00 C", 0.0);
        assert_eq!(mixed.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), vec!["A", "B", "C"]);
        let cues = vec![Cue { start: 60.0, end: 0.0, text: "Zwei".into() }, Cue { start: 0.0, end: 60.0, text: "Eins\nmehr".into() }];
        let ch = chapters_from_cues(&cues);
        assert_eq!(ch.iter().map(|c| (c.t, c.title.as_str())).collect::<Vec<_>>(), vec![(0.0, "Eins mehr"), (60.0, "Zwei")]);
        assert_eq!(super::super::chapter_at(&ch, 59.0), Some(0));
        assert_eq!(super::super::chapter_at(&ch, 60.0), Some(1));
    }
}
