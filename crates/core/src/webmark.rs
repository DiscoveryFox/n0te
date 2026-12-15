//! Marking a web page with the pen ("Markieren", 0.50): when learning together, to show
//! something on the page — not input for it. The same on every device.
//!
//! Marks are part of the page's document: n0te's script ([`MARKS_JS`]) keeps them in an SVG layer
//! over the content (no pointer events, positioned in the document), so they scroll with the
//! page, show in pictures of it ("In die Notizen") and in the picture its guests see. A new
//! document (another page) has none; the pane clears them when the address changes. A marker and
//! a pen stroke stay until cleared, a laser stroke fades a moment after the pen lifts.
//!
//! Points are page px of the view, as [`crate::webshare::WebInput`]'s (the desktop pane's page
//! px, Android's WebView px; a guest's in the shared page's `w` × `h`); the script gets them as
//! parts of the view's width and height and puts them where they are in the document then
//! (scrolled, zoomed). Guests with write rights mark too: their [`WebMark`]s go to the owner (sync
//! `Live::WebMark`), who takes only what [`for_guest`] lets through. Every script is made of
//! numbers only ([`script`]): nothing that came from elsewhere is ever text in it.

use serde::{Deserialize, Serialize};

/// How a mark looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MarkKind {
    /// Wide and see-through, as a highlighter over text: stays.
    #[default]
    Marker,
    /// Thin: to underline, circle, point with an arrow: stays.
    Pen,
    /// Glows and fades a moment after the pen lifts.
    Laser,
}

impl MarkKind {
    pub const ALL: [MarkKind; 3] = [MarkKind::Marker, MarkKind::Pen, MarkKind::Laser];

    /// Its number in the page's script (0 marker, 1 pen, 2 laser).
    pub fn code(self) -> u8 {
        match self {
            MarkKind::Marker => 0,
            MarkKind::Pen => 1,
            MarkKind::Laser => 2,
        }
    }

    /// Its name for the apps and settings ("marker", "pen", "laser").
    pub fn name(self) -> &'static str {
        match self {
            MarkKind::Marker => "marker",
            MarkKind::Pen => "pen",
            MarkKind::Laser => "laser",
        }
    }

    pub fn named(name: &str) -> Option<MarkKind> {
        MarkKind::ALL.into_iter().find(|k| k.name() == name)
    }

    /// Its width on screen (px; the page's own zoom doesn't make it thicker).
    pub fn width(self) -> f32 {
        match self {
            MarkKind::Marker => 16.0,
            MarkKind::Pen => 3.0,
            MarkKind::Laser => 4.0,
        }
    }

    /// How opaque it is (a marker lets the text show through).
    pub fn opacity(self) -> f32 {
        match self {
            MarkKind::Marker => 0.38,
            MarkKind::Pen | MarkKind::Laser => 1.0,
        }
    }

    /// Whether it fades by itself.
    pub fn fades(self) -> bool {
        self == MarkKind::Laser
    }
}

/// The colours to mark with (0xAARRGGBB, opaque; a marker is see-through by itself):
/// highlighter yellow (the first, chosen at first), red, blue, green, black.
pub const COLOURS: [u32; 5] = [0xFFFF_D60A, 0xFFFF_3B30, 0xFF0A_84FF, 0xFF34_C759, 0xFF1C_1C1E];

/// A laser stroke stays this long after the pen lifted (ms), then fades within [`FADE_MS`].
pub const LASER_STAYS_MS: u32 = 1200;
pub const FADE_MS: u32 = 600;

/// A mark's points in one message at most (more are dropped: the sender sends them in pieces).
pub const POINTS: usize = 64;
/// Points of one stroke the page keeps at most (more are dropped).
pub const STROKE_POINTS: usize = 4000;
/// Strokes a page keeps at most (the oldest go).
pub const STROKES: usize = 400;

/// A mark for a page (also from guests: sync `Live::WebMark`). New variants only at the end.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WebMark {
    /// Stroke `stroke`'s next points (x, y in page px of the view, as [`crate::webshare::WebInput`]),
    /// the first ones at the start, new ones each time after; `done` once the pen lifted (a laser
    /// stroke fades then). `colour` 0xAARRGGBB (the alpha isn't used).
    Draw { stroke: u32, kind: MarkKind, colour: u32, points: Vec<[f32; 2]>, done: bool },
    /// Everything the sender marked goes (the owner's: all marks on the page).
    Clear,
}

impl WebMark {
    /// Made safe for a `w` × `h` view: points inside it (none that isn't a number), at most
    /// [`POINTS`] (the rest dropped).
    pub fn clamped(self, w: f32, h: f32) -> WebMark {
        let w = if w.is_finite() { w.max(0.0) } else { 0.0 };
        let h = if h.is_finite() { h.max(0.0) } else { 0.0 };
        match self {
            WebMark::Draw { stroke, kind, colour, points, done } => {
                let points = points.into_iter().filter(|p| p[0].is_finite() && p[1].is_finite()).take(POINTS).map(|[x, y]| [x.clamp(0.0, w), y.clamp(0.0, h)]).collect();
                WebMark::Draw { stroke, kind, colour, points, done }
            }
            WebMark::Clear => WebMark::Clear,
        }
    }
}

/// A guest's mark for a shared page of `w` × `h` page px as the owner takes it: inside the page
/// ([`WebMark::clamped`]); None when it says nothing (no points and not the end of a stroke).
pub fn for_guest(mark: WebMark, w: u32, h: u32) -> Option<WebMark> {
    let m = mark.clamped(w.max(1) as f32 - 1.0, h.max(1) as f32 - 1.0);
    match &m {
        WebMark::Draw { points, done, .. } if points.is_empty() && !done => None,
        _ => Some(m),
    }
}

/// The marks of a page, in the page: one expression that yields the functions `draw`, `drop`
/// and `clear`. Everything is kept in the page's document, nothing in the script's globals (a
/// world of n0te's own may be new for each script, as WebKitGTK's): an SVG layer over the
/// content, positioned in the document (it scrolls with it), no pointer events, the highest
/// layer, made anew when the page removed it; a path per stroke (a laser: two) named by `who`
/// (0 the owner, a guest's number) and its stroke number. A laser fades by the page's own
/// animation and goes with the next mark.
pub const MARKS_JS: &str = r#"(function(){var w=window,d=document,NS='http://www.w3.org/2000/svg';
function all(g,q){return Array.prototype.slice.call(g.querySelectorAll(q));}
function layer(make){var g=d.querySelector('svg[data-n0te-marks]');if(!g&&make){g=d.createElementNS(NS,'svg');g.setAttribute('data-n0te-marks','1');g.setAttribute('aria-hidden','true');
g.style.cssText='position:absolute;left:0;top:0;width:1px;height:1px;overflow:visible;pointer-events:none;z-index:2147483647;margin:0;padding:0;border:0;background:none;opacity:1;transform:none;filter:none;display:block';
(d.documentElement||d.body).appendChild(g);}return g;}
function at(fx,fy){var v=w.visualViewport;var x=v?v.pageLeft+fx*v.width:w.scrollX+fx*w.innerWidth;var y=v?v.pageTop+fy*v.height:w.scrollY+fy*w.innerHeight;return[Math.round(x*10)/10,Math.round(y*10)/10];}
return{draw:function(who,id,kind,col,width,op,pts,done){var g=layer(1),now=Date.now(),k=who+':'+id;
all(g,'path[data-end]').forEach(function(p){if(+p.getAttribute('data-end')<now)p.remove();});
var ps=all(g,'path[data-k="'+k+'"]');
if(!ps.length){var v=w.visualViewport,z=v&&v.scale>0?v.scale:1,c='rgb('+(col>>16&255)+','+(col>>8&255)+','+(col&255)+')';
var mk=function(wd,o){var p=d.createElementNS(NS,'path');p.setAttribute('data-k',k);p.setAttribute('data-who',String(who));p.setAttribute('data-n','0');p.setAttribute('fill','none');p.setAttribute('stroke',c);p.setAttribute('stroke-width',String(wd/z));p.setAttribute('stroke-opacity',String(o));p.setAttribute('stroke-linecap','round');p.setAttribute('stroke-linejoin','round');g.appendChild(p);ps.push(p);};
if(kind===2){mk(width*3.2,0.25);mk(width,1);}else{mk(width,op);}
while(g.childElementCount>MAXPATHS)g.firstElementChild.remove();}
var n=+ps[0].getAttribute('data-n'),dd=ps[0].getAttribute('d')||'',mx=parseFloat(g.style.width)||1,my=parseFloat(g.style.height)||1;
for(var i=0;i+1<pts.length&&n<STROKE_POINTS;i+=2){var q=at(pts[i],pts[i+1]);dd+=(n?'L':'M')+q[0]+' '+q[1]+(n?'':'l0.01 0');n++;if(q[0]>mx)mx=q[0];if(q[1]>my)my=q[1];}
ps.forEach(function(p){p.setAttribute('d',dd);p.setAttribute('data-n',String(n));});g.style.width=Math.ceil(mx)+'px';g.style.height=Math.ceil(my)+'px';
if(done&&kind===2&&!ps[0].hasAttribute('data-end')){ps.forEach(function(p){p.setAttribute('data-end',String(now+STAYS+FADE+100));
if(p.animate){p.animate([{opacity:1},{opacity:0}],{duration:FADE,delay:STAYS,fill:'forwards'});}else{p.style.transition='opacity FADEms linear STAYSms';p.style.opacity='0';}});}
return 0;},
drop:function(who,id){var g=layer(0);if(g)all(g,'path[data-k="'+who+':'+id+'"]').forEach(function(p){p.remove();});return 0;},
clear:function(who){var g=layer(0);if(g)all(g,who<0?'path':'path[data-who="'+who+'"]').forEach(function(p){p.remove();});return 0;}};})()"#;

/// [`MARKS_JS`] with its limits put in.
fn marks_js() -> String {
    MARKS_JS
        .replace("STROKE_POINTS", &STROKE_POINTS.to_string())
        .replace("MAXPATHS", &(2 * STROKES).to_string())
        .replace("FADEms", &format!("{FADE_MS}ms"))
        .replace("STAYSms", &format!("{LASER_STAYS_MS}ms"))
        .replace("FADE", &FADE_MS.to_string())
        .replace("STAYS", &LASER_STAYS_MS.to_string())
}

/// A number for the script: finite, at most four decimals.
fn num(v: f32) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" || s == "-0" { "0".into() } else { s.to_string() }
}

/// The script that puts `mark` (by `who`: 0 the owner, else a guest's number) into a page whose
/// view is `w` × `h` page px. Only numbers go into it (a point as its part of the view, 0..1).
pub fn script(who: u32, mark: &WebMark, w: f32, h: f32) -> String {
    match mark {
        WebMark::Draw { stroke, kind, colour, points, done } => {
            let (w, h) = (if w.is_finite() && w > 0.0 { w } else { 1.0 }, if h.is_finite() && h > 0.0 { h } else { 1.0 });
            let pts: Vec<String> = points.iter().filter(|p| p[0].is_finite() && p[1].is_finite()).flat_map(|p| [num((p[0] / w).clamp(0.0, 1.0)), num((p[1] / h).clamp(0.0, 1.0))]).collect();
            format!("{}.draw({who},{stroke},{},{},{},{},[{}],{})", marks_js(), kind.code(), colour & 0x00FF_FFFF, num(kind.width()), num(kind.opacity()), pts.join(","), u8::from(*done))
        }
        WebMark::Clear => format!("{}.clear({who})", marks_js()),
    }
}

/// The script that takes all marks off the page (everyone's).
pub fn clear_all_script() -> String {
    format!("{}.clear(-1)", marks_js())
}

/// The script that takes stroke `stroke` of `who` off the page (one given up: a second finger
/// came, the system took the pen).
pub fn drop_script(who: u32, stroke: u32) -> String {
    format!("{}.drop({who},{stroke})", marks_js())
}

/// The points of a stroke not sent yet, in pieces of at most [`POINTS`]: what goes into the page
/// (or to the owner) now, given how many went before. The last piece carries `done`.
pub fn pieces(stroke: u32, kind: MarkKind, colour: u32, points: &[[f32; 2]], sent: usize, done: bool) -> Vec<WebMark> {
    let rest = points.get(sent..).unwrap_or(&[]);
    let mut out: Vec<WebMark> = rest.chunks(POINTS).map(|c| WebMark::Draw { stroke, kind, colour, points: c.to_vec(), done: false }).collect();
    match out.last_mut() {
        Some(WebMark::Draw { done: d, .. }) => *d = done,
        _ if done => out.push(WebMark::Draw { stroke, kind, colour, points: Vec::new(), done: true }),
        _ => {}
    }
    out
}

/// Marking as it goes on one device: how it marks, the stroke being drawn, what of it went out.
/// The pen's (or the mouse's) points come in with [`Drawing::point`]; what to put into the page
/// (or send to the owner) comes back, a piece at a time.
#[derive(Debug, Clone)]
pub struct Drawing {
    pub kind: MarkKind,
    pub colour: u32,
    /// The stroke being drawn: its number, its points (page px), how many went out.
    stroke: Option<(u32, Vec<[f32; 2]>, usize)>,
    next: u32,
}

/// Points closer than this to the last one (page px) are left out.
const STEP: f32 = 1.0;

impl Drawing {
    pub fn new(kind: MarkKind, colour: u32) -> Drawing {
        Drawing { kind, colour, stroke: None, next: 1 }
    }

    /// The pen went down, moved or lifted at (`x`, `y`) (page px): what goes out now. A down
    /// while a stroke is on ends that one first; a move or a lift without a down is nothing.
    pub fn point(&mut self, phase: crate::webshare::Phase, x: f32, y: f32) -> Vec<WebMark> {
        use crate::webshare::Phase;
        if !x.is_finite() || !y.is_finite() {
            return Vec::new();
        }
        let mut out = Vec::new();
        if phase == Phase::Down {
            out.extend(self.end());
            let id = self.next;
            self.next = self.next.wrapping_add(1).max(1);
            self.stroke = Some((id, vec![[x, y]], 0));
        } else {
            let Some((_, pts, _)) = self.stroke.as_mut() else { return out };
            let far = pts.last().is_none_or(|l| (l[0] - x).hypot(l[1] - y) >= STEP);
            if far && pts.len() < STROKE_POINTS {
                pts.push([x, y]);
            }
        }
        match phase {
            Phase::Up => out.extend(self.end()),
            _ => {
                if let Some((id, pts, sent)) = self.stroke.as_mut() {
                    out.extend(pieces(*id, self.kind, self.colour, pts, *sent, false));
                    *sent = pts.len();
                }
            }
        }
        out
    }

    /// The stroke ends (the pen lifted): what of it is still to go, with `done`.
    fn end(&mut self) -> Vec<WebMark> {
        match self.stroke.take() {
            Some((id, pts, sent)) => pieces(id, self.kind, self.colour, &pts, sent, true),
            None => Vec::new(),
        }
    }

    /// The stroke is given up (a second finger, the system took the pen): its number, to take it
    /// off the page.
    pub fn cancel(&mut self) -> Option<u32> {
        self.stroke.take().map(|s| s.0)
    }

    /// The points of the stroke being drawn (page px).
    pub fn points(&self) -> &[[f32; 2]] {
        self.stroke.as_ref().map_or(&[], |s| &s.1[..])
    }

    /// Whether a stroke is being drawn.
    pub fn drawing(&self) -> bool {
        self.stroke.is_some()
    }
}

/// Guests' numbers in a page's marks (0 is the owner): the first mark of a guest gives it the
/// next number, kept while the page is shared.
#[derive(Debug, Clone, Default)]
pub struct Markers {
    guests: Vec<String>,
}

impl Markers {
    /// The number of guest `device` (at most 255 guests; beyond that they share the last).
    pub fn of(&mut self, device: &str) -> u32 {
        if let Some(i) = self.guests.iter().position(|g| g == device) {
            return i as u32 + 1;
        }
        if self.guests.len() < 255 {
            self.guests.push(device.to_string());
        }
        self.guests.len() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(points: Vec<[f32; 2]>, done: bool) -> WebMark {
        WebMark::Draw { stroke: 7, kind: MarkKind::Marker, colour: COLOURS[0], points, done }
    }

    #[test]
    fn kinds_have_names_numbers_and_looks() {
        for k in MarkKind::ALL {
            assert_eq!(MarkKind::named(k.name()), Some(k));
        }
        assert_eq!(MarkKind::named("filzstift"), None);
        assert_eq!(MarkKind::ALL.map(MarkKind::code), [0, 1, 2]);
        assert!(MarkKind::Marker.width() > MarkKind::Pen.width() && MarkKind::Marker.opacity() < 1.0);
        assert!(MarkKind::Laser.fades() && !MarkKind::Marker.fades() && !MarkKind::Pen.fades());
        assert_eq!(MarkKind::default(), MarkKind::Marker);
        assert!(COLOURS.iter().all(|c| c >> 24 == 0xFF), "opaque");
    }

    #[test]
    fn a_guests_mark_lands_inside_the_page_in_pieces_or_not_at_all() {
        let m = for_guest(draw(vec![[-5.0, 3.0], [f32::NAN, 1.0], [9000.0, 9000.0], [10.0, f32::INFINITY]], false), 800, 600).unwrap();
        assert_eq!(m, draw(vec![[0.0, 3.0], [799.0, 599.0]], false), "inside, nothing that isn't a number");
        let many = (0..500).map(|i| [i as f32, 1.0]).collect();
        let WebMark::Draw { points, .. } = for_guest(draw(many, false), 800, 600).unwrap() else { panic!() };
        assert_eq!(points.len(), POINTS, "at most a piece");
        assert_eq!(for_guest(draw(vec![], false), 800, 600), None, "nothing to say");
        assert_eq!(for_guest(draw(vec![], true), 800, 600), Some(draw(vec![], true)), "the end of a stroke");
        assert_eq!(for_guest(WebMark::Clear, 0, 0), Some(WebMark::Clear));
    }

    #[test]
    fn a_stroke_goes_in_pieces_the_last_one_saying_it_ended() {
        let pts: Vec<[f32; 2]> = (0..150).map(|i| [i as f32, 0.0]).collect();
        let p = pieces(3, MarkKind::Pen, 1, &pts, 0, false);
        assert_eq!(p.len(), 3);
        assert!(matches!(&p[0], WebMark::Draw { points, done: false, .. } if points.len() == POINTS));
        assert!(matches!(&p[2], WebMark::Draw { points, done: false, .. } if points.len() == 150 - 2 * POINTS));
        let p = pieces(3, MarkKind::Pen, 1, &pts, 140, true);
        assert_eq!(p.len(), 1);
        assert!(matches!(&p[0], WebMark::Draw { points, done: true, stroke: 3, .. } if points.len() == 10 && points[0] == [140.0, 0.0]));
        // Nothing new: nothing, or just the end.
        assert!(pieces(3, MarkKind::Pen, 1, &pts, 150, false).is_empty());
        assert!(matches!(&pieces(3, MarkKind::Pen, 1, &pts, 150, true)[..], [WebMark::Draw { points, done: true, .. }] if points.is_empty()));
        assert!(pieces(3, MarkKind::Pen, 1, &pts, 999, false).is_empty());
    }

    #[test]
    fn the_script_carries_numbers_only() {
        let s = script(2, &WebMark::Draw { stroke: 9, kind: MarkKind::Laser, colour: 0xFFFF_3B30, points: vec![[400.0, 150.0], [800.0, 600.0], [-1.0, f32::NAN]], done: true }, 800.0, 600.0);
        assert!(s.ends_with(".draw(2,9,2,16726832,4,1,[0.5,0.25,1,1],1)"), "{}", &s[s.len() - 60..]);
        assert!(s.starts_with("(function(){") && s.contains("data-n0te-marks"));
        assert!(!s.contains("MAXPATHS") && !s.contains("STROKE_POINTS") && !s.contains("STAYS") && !s.contains("FADE"), "limits put in");
        assert!(s.contains(&format!("childElementCount>{}", 2 * STROKES)) && s.contains(&format!("n<{STROKE_POINTS}")) && s.contains(&format!("duration:{FADE_MS},delay:{LASER_STAYS_MS}")));
        assert!(!s.contains("__n0te"), "nothing kept in the script's globals");
        assert_eq!(script(3, &WebMark::Clear, 1.0, 1.0), format!("{}.clear(3)", marks_js()));
        assert!(clear_all_script().ends_with(".clear(-1)") && drop_script(0, 4).ends_with(".drop(0,4)"));
        // Whatever comes: the call after the page's script is digits, commas, dots and brackets.
        let odd = WebMark::Draw { stroke: u32::MAX, kind: MarkKind::Marker, colour: u32::MAX, points: vec![[f32::MAX, f32::MIN], [1e-30, -0.0]], done: false };
        for (w, h) in [(0.0, 0.0), (f32::NAN, 1.0), (1e-9, 1e9), (800.0, 600.0)] {
            let s = script(u32::MAX, &odd, w, h);
            let call = &s[marks_js().len()..];
            assert!(call.starts_with(".draw(") && call[6..].chars().all(|c| c.is_ascii_digit() || ",.[]()".contains(c)), "{call}");
        }
        assert_eq!(num(0.123456), "0.1235");
        assert_eq!(num(-0.00001), "0");
        assert_eq!(num(f32::NAN), "0");
        assert_eq!(num(16.0), "16");
    }

    #[test]
    fn drawing_sends_each_point_once_and_the_lift_ends_the_stroke() {
        use crate::webshare::Phase;
        let mut d = Drawing::new(MarkKind::Pen, COLOURS[1]);
        assert!(d.point(Phase::Move, 1.0, 1.0).is_empty(), "no stroke yet");
        let first = d.point(Phase::Down, 10.0, 10.0);
        assert!(matches!(&first[..], [WebMark::Draw { stroke: 1, points, done: false, kind: MarkKind::Pen, .. }] if *points == vec![[10.0, 10.0]]));
        assert!(d.drawing());
        assert!(d.point(Phase::Move, 10.3, 10.2).is_empty(), "too close: left out");
        let next = d.point(Phase::Move, 20.0, 10.0);
        assert!(matches!(&next[..], [WebMark::Draw { points, done: false, .. }] if *points == vec![[20.0, 10.0]]));
        assert_eq!(d.points(), &[[10.0, 10.0], [20.0, 10.0]]);
        let last = d.point(Phase::Up, 30.0, 10.0);
        assert!(matches!(&last[..], [WebMark::Draw { stroke: 1, points, done: true, .. }] if *points == vec![[30.0, 10.0]]));
        assert!(!d.drawing() && d.points().is_empty());
        // The next stroke has the next number; a down during a stroke ends it first.
        d.point(Phase::Down, 1.0, 1.0);
        let both = d.point(Phase::Down, 5.0, 5.0);
        assert!(matches!(&both[..], [WebMark::Draw { stroke: 2, done: true, .. }, WebMark::Draw { stroke: 3, done: false, .. }]), "{both:?}");
        assert_eq!(d.cancel(), Some(3));
        assert!(d.point(Phase::Up, 1.0, 1.0).is_empty(), "given up: nothing more");
        assert!(d.point(Phase::Down, f32::NAN, 1.0).is_empty());
    }

    #[test]
    fn guests_get_numbers_of_their_own() {
        let mut m = Markers::default();
        assert_eq!(m.of("a"), 1);
        assert_eq!(m.of("b"), 2);
        assert_eq!(m.of("a"), 1);
        for i in 0..400 {
            m.of(&format!("g{i}"));
        }
        assert_eq!(m.of("late"), 255, "no more than 255");
    }

    #[test]
    fn marks_go_as_json_to_the_sync_service_and_back() {
        // (On the wire, postcard: sync's proto tests.)
        let m = draw(vec![[1.5, 2.0]], true);
        let json = serde_json::to_string(&m).unwrap();
        assert_eq!(serde_json::from_str::<WebMark>(&json).unwrap(), m);
        assert_eq!(serde_json::from_str::<WebMark>("\"Clear\"").unwrap(), WebMark::Clear);
    }
}
