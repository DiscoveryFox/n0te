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

use std::path::PathBuf;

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
function rm(e){var h=e.getAttribute('data-hl');if(h&&w.CSS&&CSS.highlights)CSS.highlights.delete(h);e.remove();}
function layer(make){var g=d.querySelector('svg[data-n0te-marks]');if(!g&&make){g=d.createElementNS(NS,'svg');g.setAttribute('data-n0te-marks','1');g.setAttribute('aria-hidden','true');
g.style.cssText='position:absolute;left:0;top:0;width:1px;height:1px;overflow:visible;pointer-events:none;z-index:2147483647;margin:0;padding:0;border:0;background:none;opacity:1;transform:none;filter:none;display:block';
(d.documentElement||d.body).appendChild(g);}return g;}
function at(fx,fy){var v=w.visualViewport;var x=v?v.pageLeft+fx*v.width:w.scrollX+fx*w.innerWidth;var y=v?v.pageTop+fy*v.height:w.scrollY+fy*w.innerHeight;return[Math.round(x*10)/10,Math.round(y*10)/10];}
return{draw:function(who,id,kind,col,width,op,pts,done){var g=layer(1),now=Date.now(),k=who+':'+id;
all(g,'path[data-end]').forEach(function(p){if(+p.getAttribute('data-end')<now)p.remove();});
var ps=all(g,'path[data-k="'+k+'"]');
if(!ps.length){var v=w.visualViewport,z=v&&v.scale>0?v.scale:1,c='rgb('+(col>>16&255)+','+(col>>8&255)+','+(col&255)+')';
var mk=function(wd,o){var p=d.createElementNS(NS,'path');p.setAttribute('data-k',k);p.setAttribute('data-who',String(who));p.setAttribute('data-n','0');p.setAttribute('data-kind',String(kind));p.setAttribute('data-col',String(col));p.setAttribute('fill','none');p.setAttribute('stroke',c);p.setAttribute('stroke-width',String(wd/z));p.setAttribute('stroke-opacity',String(o));p.setAttribute('stroke-linecap','round');p.setAttribute('stroke-linejoin','round');g.appendChild(p);ps.push(p);};
if(kind===2){mk(width*3.2,0.25);mk(width,1);}else{mk(width,op);}
while(g.childElementCount>MAXPATHS)rm(g.firstElementChild);}
var n=+ps[0].getAttribute('data-n'),dd=ps[0].getAttribute('d')||'',mx=parseFloat(g.style.width)||1,my=parseFloat(g.style.height)||1;
for(var i=0;i+1<pts.length&&n<STROKE_POINTS;i+=2){var q=at(pts[i],pts[i+1]);dd+=(n?'L':'M')+q[0]+' '+q[1]+(n?'':'l0.01 0');n++;if(q[0]>mx)mx=q[0];if(q[1]>my)my=q[1];}
ps.forEach(function(p){p.setAttribute('d',dd);p.setAttribute('data-n',String(n));});g.style.width=Math.ceil(mx)+'px';g.style.height=Math.ceil(my)+'px';
if(done&&kind===2&&!ps[0].hasAttribute('data-end')){ps.forEach(function(p){p.setAttribute('data-end',String(now+STAYS+FADE+100));
if(p.animate){p.animate([{opacity:1},{opacity:0}],{duration:FADE,delay:STAYS,fill:'forwards'});}else{p.style.transition='opacity FADEms linear STAYSms';p.style.opacity='0';}});}
return 0;},
drop:function(who,id){var g=layer(0);if(g)all(g,'[data-k="'+who+':'+id+'"]').forEach(rm);return 0;},
clear:function(who){var g=layer(0);if(g)all(g,who<0?'[data-k]':'[data-who="'+who+'"]').forEach(rm);return 0;}};})()"#;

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

// --- pkg2 K: marks that snap to text and are remembered -----------------------------------------

/// Marks done right, kept: when a stroke ends, n0te's script looks at it in the page
/// ([`finish_script`]): a marker over text becomes a highlight of the words it crossed ("Marker
/// rastet auf Text ein": a range from the caret positions under the stroke, widened to whole
/// words, shown with the CSS Custom Highlight API where the engine has it — it follows the text
/// when the page lays out anew —, else as rounded rectangles in the marks' layer); and what is
/// to be remembered ("Markierungen merken") comes back as an anchor ([`Kept`]): a highlight by
/// its text with what stands before and after it and where it was (as the W3C's
/// TextQuoteSelector with a position), a stroke by the element under it and where it lay in it.
/// A page opened again gets its marks back ([`restore_script`]): the text found anew
/// ([`anchor_text`]; first the page's text is asked for, [`text_script`]), the strokes placed
/// on their elements when those are still there and about as big. Lasers are never kept.
///
/// Everything a page answers is untrusted ([`Kept::parse`] checks and limits it), and what
/// goes back into a page is JSON data, never code.
pub const KEEP_JS: &str = r#"(function(){var w=window,d=document,NS='http://www.w3.org/2000/svg';
function all(g,q){return Array.prototype.slice.call(g.querySelectorAll(q));}
function layer(){var g=d.querySelector('svg[data-n0te-marks]');if(!g){g=d.createElementNS(NS,'svg');g.setAttribute('data-n0te-marks','1');g.setAttribute('aria-hidden','true');
g.style.cssText='position:absolute;left:0;top:0;width:1px;height:1px;overflow:visible;pointer-events:none;z-index:2147483647;margin:0;padding:0;border:0;background:none;opacity:1;transform:none;filter:none;display:block';
(d.documentElement||d.body).appendChild(g);}return g;}
function grow(g,x,y){var mx=parseFloat(g.style.width)||1,my=parseFloat(g.style.height)||1;if(x>mx)g.style.width=Math.ceil(x)+'px';if(y>my)g.style.height=Math.ceil(y)+'px';}
function rgb(c){return [c>>16&255,c>>8&255,c&255];}
function texts(){var out=[],root=d.body||d.documentElement;if(!root)return out;var tw=d.createTreeWalker(root,NodeFilter.SHOW_TEXT,{acceptNode:function(n){var p=n.parentElement;return p&&/^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|TEXTAREA)$/.test(p.tagName)?NodeFilter.FILTER_REJECT:NodeFilter.FILTER_ACCEPT;}});
var n;while((n=tw.nextNode())&&out.length<300000)out.push(n);return out;}
function norm(s){return s.replace(/\s+/g,' ').trim();}
function caret(x,y){try{if(d.caretPositionFromPoint){var p=d.caretPositionFromPoint(x,y);if(p&&p.offsetNode)return [p.offsetNode,p.offset];}
if(d.caretRangeFromPoint){var r=d.caretRangeFromPoint(x,y);if(r)return [r.startContainer,r.startOffset];}}catch(e){}return null;}
function near(n,o,x,y){var L=n.data.length;if(!L)return false;var a=Math.max(0,Math.min(o,L-1)),r=d.createRange();try{r.setStart(n,a);r.setEnd(n,a+1);}catch(e){return false;}
var b=r.getBoundingClientRect();if(!b||b.height<=0)return false;var dy=y<b.top?b.top-y:(y>b.bottom?y-b.bottom:0),dx=x<b.left?b.left-x:(x>b.right?x-b.right:0);
return dy<=Math.max(4,b.height*0.4)&&dx<=Math.max(10,b.height);}
function before(a,b){if(a[0]===b[0])return a[1]<b[1];return !!(a[0].compareDocumentPosition(b[0])&Node.DOCUMENT_POSITION_FOLLOWING);}
var WORD=/[0-9A-Za-zÀ-ɏͰ-ϿЀ-ӿ_'’-]/;
function snapTo(pts){var sx=w.scrollX,sy=w.scrollY,step=Math.max(1,Math.floor(pts.length/48)),hits=[],tried=0;
for(var i=0;i<pts.length;i+=step){tried++;var x=pts[i][0]-sx,y=pts[i][1]-sy,c=caret(x,y);if(c&&c[0].nodeType===3&&near(c[0],c[1],x,y))hits.push(c);}
if(!hits.length||hits.length<tried*0.5)return null;
var a=hits[0],b=hits[0];hits.forEach(function(h){if(before(h,a))a=h;if(before(b,h))b=h;});
var s=a[1],t=a[0].data;while(s>0&&WORD.test(t.charAt(s-1)))s--;
var e=b[1],u=b[0].data;if(e<u.length&&WORD.test(u.charAt(e)))e++;while(e<u.length&&WORD.test(u.charAt(e)))e++;
var r=d.createRange();try{r.setStart(a[0],s);r.setEnd(b[0],e);}catch(x){return null;}
if(!norm(r.toString()))return null;return r;}
function sheet(){var M='n0te-hl';try{if(d.adoptedStyleSheets&&typeof CSSStyleSheet==='function'&&'replaceSync' in CSSStyleSheet.prototype){var mine=d.adoptedStyleSheets.filter(function(x){return x.cssRules.length&&x.cssRules[0].selectorText===M;});
if(mine.length)return mine[0];var sh=new CSSStyleSheet();sh.replaceSync(M+'{}');d.adoptedStyleSheets=d.adoptedStyleSheets.concat([sh]);return sh;}}catch(e){}
var st=d.querySelector('style[data-n0te-hl]');if(!st){st=d.createElement('style');st.setAttribute('data-n0te-hl','1');st.textContent=M+'{}';(d.head||d.documentElement).appendChild(st);}return st.sheet;}
function paint(who,id,col,r){var g=layer(),k=who+':'+id,c=rgb(col),el=d.createElementNS(NS,'g');el.setAttribute('data-k',k);el.setAttribute('data-who',String(who));el.setAttribute('data-kind','0');el.setAttribute('data-col',String(col));
all(g,'[data-k="'+k+'"]').forEach(function(x){var h=x.getAttribute('data-hl');if(h&&w.CSS&&CSS.highlights)CSS.highlights.delete(h);x.remove();});
var name='n0te-m'+who+'-'+id;
if(w.CSS&&CSS.highlights&&typeof Highlight==='function'){try{var sh=sheet();sh.insertRule('::highlight('+name+'){background-color:rgba('+c[0]+','+c[1]+','+c[2]+',0.42)}',sh.cssRules.length);CSS.highlights.set(name,new Highlight(r));el.setAttribute('data-hl',name);g.appendChild(el);return;}catch(e){}}
el.setAttribute('fill','rgb('+c.join(',')+')');el.setAttribute('fill-opacity','0.4');el.style.mixBlendMode='multiply';
var rs=r.getClientRects(),sx=w.scrollX,sy=w.scrollY,line=null,lines=[];
for(var i=0;i<rs.length;i++){var q=rs[i];if(q.width<1||q.height<1)continue;if(line&&Math.abs(q.top-line.top)<q.height*0.5){line.right=Math.max(line.right,q.right);line.left=Math.min(line.left,q.left);line.bottom=Math.max(line.bottom,q.bottom);}else{line={left:q.left,right:q.right,top:q.top,bottom:q.bottom};lines.push(line);}}
lines.forEach(function(l){var x=d.createElementNS(NS,'rect');x.setAttribute('x',String(l.left+sx-2));x.setAttribute('y',String(l.top+sy));x.setAttribute('width',String(l.right-l.left+4));x.setAttribute('height',String(l.bottom-l.top));x.setAttribute('rx','3');el.appendChild(x);grow(g,l.right+sx+2,l.bottom+sy);});
g.appendChild(el);}
function full(ts){var o=[],a=[],n=0;for(var i=0;i<ts.length;i++){o.push(n);a.push(ts[i].data);n+=ts[i].data.length;}return [a.join(''),o];}
function textAnchor(r,col){var ts=texts(),f=full(ts),start=-1,end=-1;for(var i=0;i<ts.length;i++){if(ts[i]===r.startContainer)start=f[1][i]+r.startOffset;if(ts[i]===r.endContainer)end=f[1][i]+r.endOffset;}
if(start<0||end<=start)return null;var t=f[0];return {t:'text',c:col,q:t.slice(start,end),p:t.slice(Math.max(0,start-PRE),start),s:t.slice(end,end+PRE),o:start};}
function inkAnchor(pts,kind,col){var x0=1e9,y0=1e9,x1=-1e9,y1=-1e9;pts.forEach(function(p){x0=Math.min(x0,p[0]);y0=Math.min(y0,p[1]);x1=Math.max(x1,p[0]);y1=Math.max(y1,p[1]);});
var e=d.elementFromPoint((x0+x1)/2-w.scrollX,(y0+y1)/2-w.scrollY),root=d.body||d.documentElement,path=[],id='',n=e;
while(n&&n!==root&&n!==d.documentElement&&path.length<DEPTH){if(n.id&&/^[A-Za-z][A-Za-z0-9_-]{0,79}$/.test(n.id)&&d.querySelectorAll('#'+n.id).length===1){id=n.id;break;}var p=n.parentElement;if(!p){n=null;break;}path.unshift([n.tagName,Array.prototype.indexOf.call(p.children,n)]);n=p;}
if(!e||!(id||n===root)){path=[];id='';e=root;}var b=e.getBoundingClientRect(),ex=b.left+w.scrollX,ey=b.top+w.scrollY;
var step=Math.max(1,Math.ceil(pts.length/MAXKEPT)),out=[];for(var i=0;i<pts.length;i+=step){out.push(Math.round((pts[i][0]-ex)*2)/2,Math.round((pts[i][1]-ey)*2)/2);}
return {t:'ink',k:kind,c:col,i:id,e:path,x:Math.round(ex),y:Math.round(ey),w:Math.round(b.width),h:Math.round(b.height),pts:out};}
function at(ts,offs,a){var lo=0,hi=offs.length-1;while(lo<hi){var m=(lo+hi+1)>>1;if(offs[m]<=a)lo=m;else hi=m-1;}var n=ts[lo];if(!n)return null;return [n,Math.min(a-offs[lo],n.data.length)];}
return{finish:function(who,id,snap,keep){var g=d.querySelector('svg[data-n0te-marks]');if(!g)return '';var ps=all(g,'path[data-k="'+who+':'+id+'"]');if(!ps.length)return '';var p=ps[ps.length-1];
var kind=+p.getAttribute('data-kind'),col=+p.getAttribute('data-col');if(kind===2)return '';
var nums=(p.getAttribute('d')||'').replace('l0.01 0','').match(/-?\d+(\.\d+)?/g)||[],pts=[];for(var i=0;i+1<nums.length;i+=2)pts.push([+nums[i],+nums[i+1]]);if(!pts.length)return '';
if(kind===0&&snap){var r=snapTo(pts);if(r&&r.toString().length<=MAXQ){var a=keep?textAnchor(r,col):null;ps.forEach(function(x){x.remove();});paint(who,id,col,r);return a?JSON.stringify(a):'';}}
return keep?JSON.stringify(inkAnchor(pts,kind,col)):'';},
text:function(){var f=full(texts());return JSON.stringify(['n0te',f[0].length>MAXTEXT?f[0].slice(0,MAXTEXT):f[0]]);},
restore:function(items){var ts=null,offs=null,placed=0,g=layer();items.forEach(function(it,i){var id=FIRST+i,k='0:'+id;all(g,'[data-k="'+k+'"]').forEach(function(x){var h=x.getAttribute('data-hl');if(h&&w.CSS&&CSS.highlights)CSS.highlights.delete(h);x.remove();});
if(it.t==='text'){if(!ts){ts=texts();offs=full(ts)[1];}var a=at(ts,offs,it.o),b=at(ts,offs,it.o+it.n);if(!a||!b)return;var r=d.createRange();try{r.setStart(a[0],a[1]);r.setEnd(b[0],b[1]);}catch(e){return;}
if(norm(r.toString())!==norm(it.q))return;paint(0,id,it.c,r);placed++;return;}
var e=it.i?d.getElementById(it.i):(d.body||d.documentElement);for(var j=0;e&&j<it.e.length;j++){var c=e.children[it.e[j][1]];e=c&&c.tagName===it.e[j][0]?c:null;}if(!e)return;
var b=e.getBoundingClientRect();if(b.width<1||b.height<1)return;var kx=it.w>0?b.width/it.w:1,ky=it.h>0?b.height/it.h:1;if(kx<0.5||kx>2||ky<0.5||ky>2)return;
var ex=b.left+w.scrollX,ey=b.top+w.scrollY,dd='',c=rgb(it.c),v=w.visualViewport,z=v&&v.scale>0?v.scale:1;
for(var q=0;q+1<it.pts.length;q+=2){var x=Math.round((ex+it.pts[q]*kx)*10)/10,y=Math.round((ey+it.pts[q+1]*ky)*10)/10;dd+=(q?'L':'M')+x+' '+y+(q?'':'l0.01 0');grow(g,x,y);}
var p=d.createElementNS(NS,'path');p.setAttribute('data-k',k);p.setAttribute('data-who','0');p.setAttribute('data-kind',String(it.k));p.setAttribute('data-col',String(it.c));p.setAttribute('fill','none');p.setAttribute('stroke','rgb('+c.join(',')+')');
p.setAttribute('stroke-width',String(it.wd/z));p.setAttribute('stroke-opacity',String(it.op));p.setAttribute('stroke-linecap','round');p.setAttribute('stroke-linejoin','round');p.setAttribute('d',dd);g.appendChild(p);placed++;});return placed;}};})()"#;

/// The text a kept highlight takes at most (UTF-16 units; a longer one stays a stroke).
pub const KEPT_TEXT: usize = 4000;
/// What stands before and after a kept highlight (UTF-16 units).
pub const KEPT_CONTEXT: usize = 32;
/// The points of a kept stroke at most.
pub const KEPT_POINTS: usize = 1500;
/// How deep a stroke's element may lie below its anchor (an id, or the body).
pub const KEPT_DEPTH: usize = 40;
/// The page's text asked for at most (UTF-16 units) to find kept highlights in.
pub const PAGE_TEXT: usize = 3_000_000;
/// Marks a page keeps at most (the oldest go), pages a notebook keeps marks of at most (the
/// longest unseen go).
pub const KEPT_PER_PAGE: usize = 300;
pub const KEPT_PAGES: usize = 500;
/// Restored marks are numbered from here (strokes drawn now count up from 1).
pub const RESTORED_FIRST: u32 = 900_000;

fn keep_js() -> String {
    KEEP_JS
        .replace("MAXTEXT", &PAGE_TEXT.to_string())
        .replace("MAXQ", &KEPT_TEXT.to_string())
        .replace("MAXKEPT", &KEPT_POINTS.to_string())
        .replace("DEPTH", &KEPT_DEPTH.to_string())
        .replace("PRE", &KEPT_CONTEXT.to_string())
        .replace("FIRST", &RESTORED_FIRST.to_string())
}

/// The script that looks at stroke `stroke` of `who` once it ended (after its last piece): with
/// `snap` a marker over text becomes a highlight of the words it crossed; with `keep` its anchor
/// comes back as JSON ([`Kept::parse`]; "" for nothing to keep). Numbers and flags only.
pub fn finish_script(who: u32, stroke: u32, snap: bool, keep: bool) -> String {
    format!("{}.finish({who},{stroke},{},{})", keep_js(), u8::from(snap), u8::from(keep))
}

/// The script that answers with the page's text as kept highlights are counted in (at most
/// [`PAGE_TEXT`] units).
pub fn text_script() -> String {
    format!("{}.text()", keep_js())
}

/// The page's text from its answer to [`text_script`] (as the engine hands it over: the JSON
/// itself, or JSON-quoted once more); None for anything else.
pub fn page_text(answer: &str) -> Option<String> {
    let a = answer.trim();
    let tagged = |j: &str| serde_json::from_str::<(String, String)>(j).ok().filter(|(tag, _)| tag == "n0te").map(|(_, t)| t);
    tagged(a).or_else(|| serde_json::from_str::<String>(a).ok().and_then(|inner| tagged(&inner))).map(|t| t.encode_utf16().take(PAGE_TEXT).collect::<Vec<u16>>()).map(|u| String::from_utf16_lossy(&u))
}

/// The script that puts `items` (from [`placements`]) back into the page as the owner's marks;
/// it answers how many it could place. The items go in as JSON data.
pub fn restore_script(items: &[Placed]) -> String {
    let data = serde_json::to_string(items).unwrap_or_else(|_| "[]".into());
    format!("{}.restore({data})", keep_js())
}

/// A remembered mark, as the page described it when it was made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum Kept {
    /// A highlight: its text (`q`), what stands before (`p`) and after it (`s`), where it began
    /// in the page's text (`o`, UTF-16 units), its colour.
    #[serde(rename = "text")]
    Text { c: u32, q: String, p: String, s: String, o: u32 },
    /// A stroke: its kind (marker 0, pen 1), colour, the element under it (an id it has or an
    /// ancestor has, `i`, then the element children (tag, index) down to it, `e`), the element's
    /// place and size then (`x`, `y`, `w`, `h`, page px) and the stroke's points in it (x, y, …).
    #[serde(rename = "ink")]
    Ink { k: u8, c: u32, i: String, e: Vec<(String, u32)>, x: f32, y: f32, w: f32, h: f32, pts: Vec<f32> },
}

impl Kept {
    /// A page's answer to [`finish_script`] (as the engine hands it over: the JSON itself, or
    /// JSON-quoted once more), checked: None for nothing, or anything out of bounds.
    pub fn parse(answer: &str) -> Option<Kept> {
        let a = answer.trim();
        if a.is_empty() || a.len() > 200_000 {
            return None;
        }
        let json = if a.starts_with('"') { serde_json::from_str::<String>(a).ok()? } else { a.to_string() };
        if json.is_empty() {
            return None;
        }
        serde_json::from_str::<Kept>(&json).ok()?.checked()
    }

    /// Itself when everything is within bounds (see the limits above).
    pub fn checked(self) -> Option<Kept> {
        let colour_ok = |c: u32| c <= 0x00FF_FFFF || c >> 24 == 0xFF;
        match &self {
            Kept::Text { c, q, p, s, o } => {
                let units = |t: &str| t.encode_utf16().count();
                (colour_ok(*c) && !q.trim().is_empty() && units(q) <= KEPT_TEXT && units(p) <= KEPT_CONTEXT && units(s) <= KEPT_CONTEXT && (*o as usize) < PAGE_TEXT).then_some(self)
            }
            Kept::Ink { k, c, i, e, x, y, w, h, pts } => {
                let id_ok = i.len() <= 80 && i.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-');
                let path_ok = e.len() <= KEPT_DEPTH && e.iter().all(|(tag, n)| !tag.is_empty() && tag.len() <= 24 && tag.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == ':') && *n < 100_000);
                let nums = [*x, *y, *w, *h].iter().all(|v| v.is_finite() && v.abs() <= 1e6) && *w >= 0.0 && *h >= 0.0;
                let pts_ok = !pts.is_empty() && pts.len() % 2 == 0 && pts.len() <= 2 * KEPT_POINTS && pts.iter().all(|v| v.is_finite() && v.abs() <= 1e6);
                (*k <= 1 && colour_ok(*c) && id_ok && path_ok && nums && pts_ok).then_some(self)
            }
        }
    }
}

/// A remembered mark as the page puts it back ([`restore_script`]): a highlight at `o`, `n`
/// units long in the page's text now (with its text, checked once more there), or a stroke as
/// kept with its look.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "t")]
pub enum Placed {
    #[serde(rename = "text")]
    Text { o: u32, n: u32, q: String, c: u32 },
    #[serde(rename = "ink")]
    Ink { k: u8, c: u32, i: String, e: Vec<(String, u32)>, x: f32, y: f32, w: f32, h: f32, pts: Vec<f32>, wd: f32, op: f32 },
}

/// What of `kept` can go back into a page whose text is `page` (None: not asked, because no
/// highlight is kept): highlights found in it, strokes as they are (the page places them).
pub fn placements(kept: &[Kept], page: Option<&str>) -> Vec<Placed> {
    let units: Option<Vec<u16>> = page.map(|t| t.encode_utf16().take(PAGE_TEXT).collect());
    kept.iter()
        .filter_map(|k| match k {
            Kept::Text { c, q, p, s, o } => {
                let (start, end) = anchor_text(units.as_deref()?, q, p, s, *o as usize)?;
                Some(Placed::Text { o: start as u32, n: (end - start) as u32, q: q.clone(), c: c & 0x00FF_FFFF })
            }
            Kept::Ink { k, c, i, e, x, y, w, h, pts } => {
                let kind = if *k == 0 { MarkKind::Marker } else { MarkKind::Pen };
                Some(Placed::Ink { k: *k, c: c & 0x00FF_FFFF, i: i.clone(), e: e.clone(), x: *x, y: *y, w: *w, h: *h, pts: pts.clone(), wd: kind.width(), op: kind.opacity() })
            }
        })
        .collect()
}

/// Whether any of `kept` is a highlight (then the page's text is asked for).
pub fn needs_text(kept: &[Kept]) -> bool {
    kept.iter().any(|k| matches!(k, Kept::Text { .. }))
}

/// Text with every run of white space as one space: its units and, for each, where it was in the
/// original (so a match maps back).
fn squeezed(t: &[u16]) -> (Vec<u16>, Vec<usize>) {
    let space = |u: u16| matches!(u, 0x20 | 0x09 | 0x0A | 0x0B | 0x0C | 0x0D | 0xA0 | 0x2028 | 0x2029 | 0x3000 | 0x2000..=0x200A | 0x202F | 0x205F);
    let mut out = Vec::with_capacity(t.len());
    let mut at = Vec::with_capacity(t.len());
    let mut last_space = false;
    for (i, &u) in t.iter().enumerate() {
        if space(u) {
            if !last_space {
                out.push(0x20);
                at.push(i);
            }
            last_space = true;
        } else {
            out.push(u);
            at.push(i);
            last_space = false;
        }
    }
    (out, at)
}

fn squeeze(s: &str) -> Vec<u16> {
    let u: Vec<u16> = s.encode_utf16().collect();
    let (mut v, _) = squeezed(&u);
    while v.first() == Some(&0x20) {
        v.remove(0);
    }
    while v.last() == Some(&0x20) {
        v.pop();
    }
    v
}

/// Where `needle` occurs in `hay` (at most `max` places), by Knuth–Morris–Pratt.
fn occurrences(hay: &[u16], needle: &[u16], max: usize) -> Vec<usize> {
    let m = needle.len();
    if m == 0 || m > hay.len() {
        return Vec::new();
    }
    let mut fail = vec![0usize; m];
    let mut k = 0;
    for i in 1..m {
        while k > 0 && needle[i] != needle[k] {
            k = fail[k - 1];
        }
        if needle[i] == needle[k] {
            k += 1;
        }
        fail[i] = k;
    }
    let mut out = Vec::new();
    k = 0;
    for (i, &u) in hay.iter().enumerate() {
        while k > 0 && u != needle[k] {
            k = fail[k - 1];
        }
        if u == needle[k] {
            k += 1;
        }
        if k == m {
            out.push(i + 1 - m);
            if out.len() >= max {
                break;
            }
            k = fail[k - 1];
        }
    }
    out
}

/// Where a kept highlight is in the page's text now (`page`, UTF-16 units): its text `q` found
/// with white space as one space, among several places the one whose surroundings fit `prefix`
/// and `suffix` best, then the nearest to where it was (`hint`). The start and end (units of
/// `page`); None when the text isn't there any more.
pub fn anchor_text(page: &[u16], q: &str, prefix: &str, suffix: &str, hint: usize) -> Option<(usize, usize)> {
    let (hay, at) = squeezed(page);
    let needle = squeeze(q);
    if needle.is_empty() {
        return None;
    }
    let found = occurrences(&hay, &needle, 1000);
    let (pre, suf) = (squeeze(prefix), squeeze(suffix));
    let score = |i: usize| -> (usize, i64) {
        // How much of what stood before (from its end) and after (from its start) is there.
        let mut before = hay[..i].iter().rev().skip_while(|u| **u == 0x20).zip(pre.iter().rev()).take_while(|(a, b)| a == b).count();
        let end = i + needle.len();
        let mut after = hay[end.min(hay.len())..].iter().skip_while(|u| **u == 0x20).zip(suf.iter()).take_while(|(a, b)| a == b).count();
        if pre.is_empty() && i == 0 {
            before = 1;
        }
        if suf.is_empty() && end >= hay.len() {
            after = 1;
        }
        let distance = (at[i] as i64 - hint as i64).abs();
        (before + after, -distance)
    };
    let best = found.into_iter().max_by_key(|i| score(*i))?;
    let start = at[best];
    let last = at[best + needle.len() - 1];
    Some((start, last + 1))
}

/// A page's address as its marks are kept under: without the fragment and tracking parameters,
/// the scheme and host in lower case (None for what isn't a web page).
pub fn page_key(url: &str) -> Option<String> {
    let url = url.trim();
    if !crate::webshare::is_web(url) {
        return None;
    }
    let url = url.split('#').next().unwrap_or(url);
    let (scheme, rest) = url.split_once("://")?;
    let (host, path) = match rest.find(['/', '?']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let path = if path.is_empty() { "/" } else { path };
    let tracking = |k: &str| k.starts_with("utm_") || matches!(k, "fbclid" | "gclid" | "mc_cid" | "mc_eid" | "msclkid");
    let query: Vec<&str> = query.split('&').filter(|p| !p.is_empty() && !tracking(p.split('=').next().unwrap_or(""))).collect();
    let mut key = format!("{}://{}{}", scheme.to_lowercase(), host.to_lowercase(), path);
    if !query.is_empty() {
        key.push('?');
        key.push_str(&query.join("&"));
    }
    (key.len() <= 2048).then_some(key)
}

/// A notebook's marks of web pages on this device ("Markierungen merken"): one file per
/// notebook in a folder of their own, the pages' marks in it by [`page_key`], newest last.
#[derive(Debug, Clone)]
pub struct MarkStore {
    pub dir: PathBuf,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Book {
    #[serde(default)]
    pages: std::collections::BTreeMap<String, Page>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Page {
    /// When it was last marked or opened (ms): the longest unseen go first.
    #[serde(default)]
    at: i64,
    #[serde(default)]
    marks: Vec<Kept>,
}

impl MarkStore {
    pub fn new(dir: impl Into<PathBuf>) -> MarkStore {
        MarkStore { dir: dir.into() }
    }

    /// The file of notebook `nb` (its id as a file name, made safe).
    fn file(&self, nb: &str) -> PathBuf {
        let safe: String = nb.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(80).collect();
        let name = if safe.is_empty() || safe.len() != nb.len() { blake3::hash(nb.as_bytes()).to_hex()[..24].to_string() } else { safe };
        self.dir.join(format!("{name}.json"))
    }

    fn read(&self, nb: &str) -> Book {
        let path = self.file(nb);
        if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > 16 << 20 {
            return Book::default();
        }
        std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<Book>(&t).ok()).unwrap_or_default()
    }

    fn write(&self, nb: &str, b: &Book) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let path = self.file(nb);
        if b.pages.is_empty() {
            let _ = std::fs::remove_file(&path);
            return Ok(());
        }
        let tmp = path.with_extension("json.part");
        std::fs::write(&tmp, serde_json::to_string(b).unwrap_or_default())?;
        std::fs::rename(tmp, path)
    }

    /// The marks kept for page `url` of notebook `nb` (checked again, oldest first).
    pub fn marks(&self, nb: &str, url: &str) -> Vec<Kept> {
        let Some(key) = page_key(url) else { return Vec::new() };
        self.read(nb).pages.remove(&key).map(|p| p.marks.into_iter().filter_map(Kept::checked).collect()).unwrap_or_default()
    }

    /// Keeps `mark` for page `url` of notebook `nb` at `now` (ms): at most [`KEPT_PER_PAGE`] a
    /// page (the oldest go), [`KEPT_PAGES`] pages (the longest unseen go).
    pub fn add(&self, nb: &str, url: &str, mark: Kept, now: i64) -> std::io::Result<()> {
        let (Some(key), Some(mark)) = (page_key(url), mark.checked()) else { return Ok(()) };
        let mut b = self.read(nb);
        let page = b.pages.entry(key.clone()).or_default();
        page.at = now;
        page.marks.push(mark);
        let over = page.marks.len().saturating_sub(KEPT_PER_PAGE);
        page.marks.drain(..over);
        while b.pages.len() > KEPT_PAGES {
            let Some(oldest) = b.pages.iter().filter(|(k, _)| **k != key).min_by_key(|(_, p)| p.at).map(|(k, _)| k.clone()) else { break };
            b.pages.remove(&oldest);
        }
        self.write(nb, &b)
    }

    /// "Markierungen dieser Seite löschen": page `url` of notebook `nb` keeps none.
    pub fn clear_page(&self, nb: &str, url: &str) -> std::io::Result<()> {
        let Some(key) = page_key(url) else { return Ok(()) };
        let mut b = self.read(nb);
        if b.pages.remove(&key).is_some() {
            self.write(nb, &b)?;
        }
        Ok(())
    }

    /// "Alle gemerkten Markierungen löschen": every notebook's.
    pub fn clear_all(&self) -> std::io::Result<()> {
        match std::fs::remove_dir_all(&self.dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// How many marks are kept in all (the settings show it).
    pub fn count(&self) -> usize {
        let Ok(dir) = std::fs::read_dir(&self.dir) else { return 0 };
        dir.filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| std::fs::read_to_string(e.path()).ok())
            .filter_map(|t| serde_json::from_str::<Book>(&t).ok())
            .map(|b| b.pages.values().map(|p| p.marks.len()).sum::<usize>())
            .sum()
    }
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

    // pkg2 K

    fn u(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn a_kept_highlight_is_found_again_after_the_page_changed() {
        let page = "Intro. Die Photosynthese wandelt Licht in Energie um. Mehr Text.";
        let q = "Photosynthese wandelt Licht";
        let o = page.find(q).unwrap();
        assert_eq!(anchor_text(&u(page), q, "Intro. Die ", " in Energie", o), Some((o, o + q.len())));
        // New text before it, other line breaks and spaces inside: still found, mapped back.
        let changed = "Neu oben!\n\nIntro. Die Photosynthese\n   wandelt Licht in Energie um.";
        let (a, b) = anchor_text(&u(changed), q, "Intro. Die ", " in Energie", o).unwrap();
        assert_eq!(&changed[a..b], "Photosynthese\n   wandelt Licht");
        // Gone: nothing.
        assert_eq!(anchor_text(&u("Ganz anderer Text"), q, "", "", 0), None);
        assert_eq!(anchor_text(&u(page), "   ", "", "", 0), None);
    }

    #[test]
    fn an_ambiguous_quote_goes_where_its_surroundings_fit_then_nearest() {
        let page = "Ein Hund bellt. Eine Katze schläft. Ein Hund schläft.";
        // (Places in UTF-16 units, as the page counts: "ä" is one.)
        let first = u(&page[..page.find("Hund").unwrap()]).len();
        let second = u(&page[..page.rfind("Hund").unwrap()]).len();
        assert_eq!(anchor_text(&u(page), "Hund", "Ein ", " schläft", 0).map(|r| r.0), Some(second), "the suffix decides");
        assert_eq!(anchor_text(&u(page), "Hund", "Ein ", " bellt", 999).map(|r| r.0), Some(first));
        // Nothing around it known: the nearest to where it was.
        assert_eq!(anchor_text(&u(page), "Hund", "", "", second + 2).map(|r| r.0), Some(second));
        assert_eq!(anchor_text(&u(page), "Hund", "", "", 0).map(|r| r.0), Some(first));
        // UTF-16 units: text with emoji before it.
        let emoji = "😀😀 Hund";
        let (a, b) = anchor_text(&u(emoji), "Hund", "", "", 0).unwrap();
        assert_eq!((a, b), (5, 9), "two surrogate pairs and a space");
    }

    #[test]
    fn the_pages_answer_is_checked_before_it_is_kept() {
        let text = r#"{"t":"text","c":16766474,"q":"Licht","p":"Die ","s":" in","o":12}"#;
        assert_eq!(Kept::parse(text), Some(Kept::Text { c: 16766474, q: "Licht".into(), p: "Die ".into(), s: " in".into(), o: 12 }));
        // WebView2 and Android hand it over JSON-quoted once more.
        let quoted = serde_json::to_string(text).unwrap();
        assert!(Kept::parse(&quoted).is_some());
        let ink = r#"{"t":"ink","k":1,"c":255,"i":"main","e":[["DIV",2],["P",0]],"x":10,"y":20,"w":300,"h":40,"pts":[1,2,3.5,4]}"#;
        assert!(matches!(Kept::parse(ink), Some(Kept::Ink { k: 1, .. })));
        for bad in [
            "",
            "\"\"",
            "0",
            "null",
            r#"{"t":"text","c":1,"q":"   ","p":"","s":"","o":0}"#,
            r#"{"t":"ink","k":2,"c":1,"i":"","e":[],"x":0,"y":0,"w":1,"h":1,"pts":[1,2]}"#,
            r#"{"t":"ink","k":1,"c":1,"i":"a b","e":[],"x":0,"y":0,"w":1,"h":1,"pts":[1,2]}"#,
            r#"{"t":"ink","k":1,"c":1,"i":"","e":[["<script>",0]],"x":0,"y":0,"w":1,"h":1,"pts":[1,2]}"#,
            r#"{"t":"ink","k":1,"c":1,"i":"","e":[],"x":0,"y":0,"w":1,"h":1,"pts":[1]}"#,
            r#"{"t":"ink","k":1,"c":1,"i":"","e":[],"x":1e30,"y":0,"w":1,"h":1,"pts":[1,2]}"#,
            r#"{"t":"script","js":"alert(1)"}"#,
        ] {
            assert_eq!(Kept::parse(bad), None, "{bad}");
        }
        let long = format!(r#"{{"t":"text","c":1,"q":"{}","p":"","s":"","o":0}}"#, "a".repeat(KEPT_TEXT + 1));
        assert_eq!(Kept::parse(&long), None);
        let many: Vec<String> = (0..2 * KEPT_POINTS + 2).map(|i| i.to_string()).collect();
        let too_many = format!(r#"{{"t":"ink","k":1,"c":1,"i":"","e":[],"x":0,"y":0,"w":1,"h":1,"pts":[{}]}}"#, many.join(","));
        assert_eq!(Kept::parse(&too_many), None);
    }

    #[test]
    fn kept_marks_go_back_as_data_with_their_place_in_the_text() {
        let kept = vec![
            Kept::Text { c: 0xFFFF_D60A, q: "Licht".into(), p: "Die ".into(), s: " in".into(), o: 4 },
            Kept::Text { c: 1, q: "fehlt".into(), p: String::new(), s: String::new(), o: 0 },
            Kept::Ink { k: 0, c: 2, i: String::new(), e: vec![("DIV".into(), 1)], x: 0.0, y: 0.0, w: 10.0, h: 10.0, pts: vec![1.0, 2.0] },
        ];
        assert!(needs_text(&kept) && !needs_text(&kept[2..]));
        let placed = placements(&kept, Some("Die Licht in Energie"));
        assert_eq!(placed.len(), 2, "the missing text is left out");
        assert_eq!(placed[0], Placed::Text { o: 4, n: 5, q: "Licht".into(), c: 0xFF_D60A });
        assert!(matches!(&placed[1], Placed::Ink { wd, op, .. } if *wd == MarkKind::Marker.width() && *op == MarkKind::Marker.opacity()));
        assert_eq!(placements(&kept, None).len(), 1, "no text asked: strokes only");
        let js = restore_script(&placed);
        assert!(js.ends_with(&format!(".restore({})", serde_json::to_string(&placed).unwrap())));
        // A quote with quotes and a script end in it stays data.
        let evil = vec![Placed::Text { o: 0, n: 3, q: "\"});alert(1)//</script>".into(), c: 0 }];
        let js = restore_script(&evil);
        assert!(js.ends_with(r#".restore([{"t":"text","o":0,"n":3,"q":"\"});alert(1)//</script>","c":0}])"#), "{}", &js[js.len() - 90..]);
        assert!(finish_script(3, 7, true, false).ends_with(".finish(3,7,1,0)"));
        assert!(text_script().ends_with(".text()"));
        // The page's text, however the engine hands it over; nothing else is taken for it.
        let raw = serde_json::to_string(&("n0te", "\"Hallo\" Welt")).unwrap();
        assert_eq!(page_text(&raw).as_deref(), Some("\"Hallo\" Welt"));
        assert_eq!(page_text(&serde_json::to_string(&raw).unwrap()).as_deref(), Some("\"Hallo\" Welt"), "quoted once more");
        assert_eq!(page_text("\"Hallo\""), None);
        assert_eq!(page_text("[\"evil\",\"x\"]"), None);
        for js in [finish_script(0, 1, true, true), text_script(), restore_script(&[])] {
            for limit in ["MAXTEXT", "MAXQ", "MAXKEPT", "DEPTH", "PRE", "FIRST"] {
                assert!(!js.contains(limit), "{limit} put in");
            }
            assert!(js.contains(&RESTORED_FIRST.to_string()) && !js.contains("__n0te"));
        }
    }

    #[test]
    fn page_keys_leave_out_fragments_and_tracking() {
        assert_eq!(page_key("HTTPS://De.Wikipedia.org/wiki/Licht#Physik").as_deref(), Some("https://de.wikipedia.org/wiki/Licht"));
        assert_eq!(page_key("https://a.de?utm_source=x&id=3&fbclid=y").as_deref(), Some("https://a.de/?id=3"));
        assert_eq!(page_key("https://a.de").as_deref(), Some("https://a.de/"));
        assert_eq!(page_key("https://a.de/Pfad/"), Some("https://a.de/Pfad/".into()), "the path's case stays");
        assert_eq!(page_key("file:///etc/passwd"), None);
        assert_eq!(page_key(&format!("https://a.de/{}", "x".repeat(3000))), None);
    }

    #[test]
    fn the_store_keeps_marks_per_notebook_and_page_within_limits() {
        let dir = std::env::temp_dir().join(format!("n0te-marks-{}-{}", std::process::id(), line!()));
        let _ = std::fs::remove_dir_all(&dir);
        let st = MarkStore::new(&dir);
        let mark = |i: u32| Kept::Text { c: 1, q: format!("Wort {i}"), p: String::new(), s: String::new(), o: i };
        st.add("nb-1", "https://a.de/x#frag", mark(1), 10).unwrap();
        st.add("nb-1", "https://a.de/x", mark(2), 11).unwrap();
        st.add("nb-2", "https://a.de/x", mark(3), 12).unwrap();
        assert_eq!(st.marks("nb-1", "https://A.de/x"), vec![mark(1), mark(2)]);
        assert_eq!(st.marks("nb-2", "https://a.de/x"), vec![mark(3)], "per notebook");
        assert!(st.marks("nb-1", "https://a.de/y").is_empty());
        assert_eq!(st.count(), 3);
        // Odd notebook ids still get a file of their own, inside the folder.
        st.add("../../etc", "https://a.de/", mark(4), 13).unwrap();
        assert_eq!(st.marks("../../etc", "https://a.de/"), vec![mark(4)]);
        assert!(std::fs::read_dir(&dir).unwrap().all(|e| e.unwrap().path().parent() == Some(dir.as_path())));
        // A page keeps the newest; a notebook the pages seen last.
        for i in 0..(KEPT_PER_PAGE as u32 + 5) {
            st.add("nb-3", "https://b.de/", mark(i), 100).unwrap();
        }
        let kept = st.marks("nb-3", "https://b.de/");
        assert_eq!(kept.len(), KEPT_PER_PAGE);
        assert_eq!(kept[0], mark(5));
        for i in 0..(KEPT_PAGES as i64 + 3) {
            st.add("nb-4", &format!("https://c.de/{i}"), mark(0), 1000 + i).unwrap();
        }
        assert!(st.marks("nb-4", "https://c.de/0").is_empty() && st.marks("nb-4", "https://c.de/2").is_empty(), "the longest unseen went");
        assert_eq!(st.marks("nb-4", &format!("https://c.de/{}", KEPT_PAGES + 2)).len(), 1);
        // Out-of-bounds marks aren't kept; a damaged file is nothing.
        st.add("nb-1", "https://a.de/z", Kept::Text { c: 1, q: " ".into(), p: String::new(), s: String::new(), o: 0 }, 1).unwrap();
        assert!(st.marks("nb-1", "https://a.de/z").is_empty());
        std::fs::write(st.file("nb-5"), "{not json").unwrap();
        assert!(st.marks("nb-5", "https://a.de/").is_empty());
        // This page's, then all.
        st.clear_page("nb-1", "https://a.de/x").unwrap();
        assert!(st.marks("nb-1", "https://a.de/x").is_empty());
        assert_eq!(st.marks("nb-2", "https://a.de/x").len(), 1);
        st.clear_all().unwrap();
        assert_eq!(st.count(), 0);
        st.clear_all().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
