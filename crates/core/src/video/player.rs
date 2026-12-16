//! n0te's video player, the same on every device: a web view showing the video's page (or n0te's
//! own player page for a local file, [`PLAYER_HTML`]) whose `<video>` n0te controls with
//! [`PLAYER_JS`] (called through [`script`]; it answers JSON, read here with limits: whatever a
//! page says is untrusted). Also what the apps decide alike around it: the A–B loop
//! ([`AbLoop`]), pausing while the pen writes ([`PenPause`]), watching together ([`Watch`],
//! [`drift_seek`]) and serving a local file to the player ([`byte_range`]).

use serde::{Deserialize, Serialize};

use super::MAX_TIME;

/// Speeds offered (the player's speed button steps through them).
pub const SPEEDS: &[f64] = &[0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];
/// "±10 s" on the mini player.
pub const SKIP_S: f64 = 10.0;
/// "±5 s" from the keyboard.
pub const KEY_SKIP_S: f64 = 5.0;

/// The speed after `r` (up) or before it (down), within [`SPEEDS`].
pub fn next_speed(r: f64, up: bool) -> f64 {
    if up {
        SPEEDS.iter().copied().find(|s| *s > r + 0.01).unwrap_or(SPEEDS[SPEEDS.len() - 1])
    } else {
        SPEEDS.iter().rev().copied().find(|s| *s < r - 0.01).unwrap_or(SPEEDS[0])
    }
}

/// "1×", "1,5×", "0,75×".
pub fn speed_label(r: f64) -> String {
    let s = format!("{:.2}", r);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{}×", s.replace('.', ","))
}

// --- the script in the page ----------------------------------------------------------------------

/// n0te's script for a page's video, as a function `(command, argument)` → JSON text. It picks
/// the page's video (the one picked before while it is there, else the one the address asks for
/// with `#n0te-video=k` ([`PageVideo`]), else the playing one, else the largest; also in frames
/// of the same site) and marks it `data-n0te-video`. Commands:
/// `state` (and every command that changes something answers it): `{ok,t,d,p,r,e,m,x,y,w,h,vw,
/// vh,ld,url,title,n,iw,ih,emb}`; `play`, `pause`, `seek` (s), `skip` (±s), `rate`, `mute` (also
/// through YouTube's own player, which keeps its own muted state — its API where the script runs
/// in the page's world, its "unmute" button where not — and with the volume up),
/// `show` (scrolls it into view); `grab` (max width: `{ok,w,h,t,data}` a JPEG data URL of the
/// frame, or `{ok:false,why}` where the page's video may not be read); `thumb` (`{ok,t,g}`: the
/// frame as [`super::slides`]' grey cells); `info` (title, duration, description, picture,
/// tracks, chapters YouTube shows, caption files the page loaded); `cues` (the cues of its text
/// tracks); `fetch` (an address: fetched by the page, its answer kept) and `fetched` (that
/// answer once there). No state is kept in scripts (Linux runs them in a world of their own that
/// doesn't last): only on the page's elements.
pub const PLAYER_JS: &str = r#"(function(cmd,arg){
var d=document,w=window,A='data-n0te-video';
function vids(){var out=[].slice.call(d.querySelectorAll('video'));var fs=d.querySelectorAll('iframe');for(var i=0;i<fs.length&&i<20;i++){try{var fd=fs[i].contentDocument;if(fd){var r=fs[i].getBoundingClientRect();[].forEach.call(fd.querySelectorAll('video'),function(v){v.__n0off=[r.left,r.top];out.push(v);});}}catch(e){}}return out;}
function pick(){var vs=vids(),best=null,bs=-1,i,v;for(i=0;i<vs.length;i++){v=vs[i];if(v.getAttribute(A)==='1'&&v.isConnected){return v;}}
var hm=/(?:^|[#&])n0te-video=(\d{1,3})(?:&|$)/.exec(location.hash||'');if(hm&&vs[+hm[1]]){v=vs[+hm[1]];v.setAttribute(A,'1');return v;}
for(i=0;i<vs.length;i++){v=vs[i];var r=v.getBoundingClientRect(),s=r.width*r.height;if(!v.paused&&!v.ended){s+=1e9;}if(v.readyState>0){s+=1e6;}if(s>bs){bs=s;best=v;}}
if(best){for(i=0;i<vs.length;i++){vs[i].removeAttribute(A);}best.setAttribute(A,'1');}return best;}
function emb(){var out=[];[].forEach.call(d.querySelectorAll('iframe[src]'),function(f){var s=f.src||'';if(out.length<5&&/youtube(-nocookie)?\.com\/embed\/|player\.vimeo\.com\/video\/|\/embed|\/video|\/media|\/player/i.test(s)){out.push(s);}});return out;}
function st(v){if(!v){return {ok:false,n:0,url:location.href,title:d.title,emb:emb(),iw:w.innerWidth,ih:w.innerHeight};}
var r=v.getBoundingClientRect(),o=v.__n0off||[0,0];
return {ok:true,t:v.currentTime||0,d:isFinite(v.duration)?v.duration:0,p:v.paused,r:v.playbackRate,e:v.ended,m:v.muted,x:r.left+o[0],y:r.top+o[1],w:r.width,h:r.height,vw:v.videoWidth,vh:v.videoHeight,ld:v.readyState,url:location.href,title:d.title,n:vids().length,iw:w.innerWidth,ih:w.innerHeight,emb:emb()};}
function grab(v,maxw){if(!v||!v.videoWidth){return {ok:false,why:'none'};}var W=v.videoWidth,H=v.videoHeight;if(maxw>0&&W>maxw){H=Math.round(H*maxw/W);W=maxw;}
try{var c=d.createElement('canvas');c.width=W;c.height=H;c.getContext('2d').drawImage(v,0,0,W,H);return {ok:true,w:W,h:H,t:v.currentTime,data:c.toDataURL('image/jpeg',0.9)};}catch(e){return {ok:false,why:'tainted',t:v.currentTime};}}
function thumb(v){if(!v||!v.videoWidth){return {ok:false,why:'none'};}
try{var c=d.createElement('canvas');c.width=128;c.height=72;var g=c.getContext('2d');g.drawImage(v,0,0,128,72);var px=g.getImageData(0,0,128,72).data,out=[];
for(var ty=0;ty<18;ty++){for(var tx=0;tx<32;tx++){var s=0;for(var y=0;y<4;y++){for(var x=0;x<4;x++){var i=((ty*4+y)*128+tx*4+x)*4;s+=px[i]*0.299+px[i+1]*0.587+px[i+2]*0.114;}}out.push(Math.round(s/16));}}
return {ok:true,t:v.currentTime,g:out};}catch(e){return {ok:false,why:'tainted'};}}
function ytJson(name){var ss=d.getElementsByTagName('script');for(var i=0;i<ss.length;i++){var s=ss[i].textContent||'';var k=s.indexOf(name);if(k<0){continue;}var b=s.indexOf('{',k);if(b<0||b-k>name.length+8){continue;}
var depth=0,str=false,esc=false;for(var j=b;j<s.length&&j<b+8e6;j++){var ch=s.charCodeAt(j);if(str){if(esc){esc=false;}else if(ch===92){esc=true;}else if(ch===34){str=false;}}else if(ch===34){str=true;}else if(ch===123){depth++;}else if(ch===125){depth--;if(depth===0){try{return JSON.parse(s.slice(b,j+1));}catch(e){return null;}}}}}return null;}
function chapters(root){var out=[],stack=[root],n=0;while(stack.length&&n<300000&&out.length<500){var x=stack.pop();n++;if(!x||typeof x!=='object'){continue;}
if(x.chapterRenderer){var c=x.chapterRenderer,t=(c.title&&c.title.simpleText)||'';if(typeof c.timeRangeStartMillis==='number'){out.push([c.timeRangeStartMillis/1000,String(t).slice(0,200)]);}continue;}
for(var k in x){if(Object.prototype.hasOwnProperty.call(x,k)){var y=x[k];if(y&&typeof y==='object'){stack.push(y);}}}}return out;}
function info(v){var o={url:location.href,title:d.title,poster:'',desc:'',chapters:[],tracks:[],perf:[],d:v&&isFinite(v.duration)?v.duration:0,emb:emb()};
if(v&&v.poster){o.poster=v.poster;}var og=d.querySelector('meta[property="og:image"]');if(!o.poster&&og){o.poster=og.content||'';}
var ogt=d.querySelector('meta[property="og:title"]');if(ogt&&ogt.content){o.title=ogt.content;}
if(v){[].forEach.call(v.querySelectorAll('track'),function(t){if(o.tracks.length<30){o.tracks.push({kind:t.kind||'',label:t.label||'',lang:t.srclang||'',src:t.src||''});}});}
var pr=ytJson('ytInitialPlayerResponse');var vd=pr&&pr.videoDetails;if(vd&&location.href.indexOf(vd.videoId)<0){pr=null;vd=null;}
if(pr){try{if(vd.title){o.title=vd.title;}if(vd.shortDescription){o.desc=String(vd.shortDescription).slice(0,20000);}if(vd.lengthSeconds){o.d=+vd.lengthSeconds||o.d;}
var th=(vd.thumbnail&&vd.thumbnail.thumbnails)||[];if(th.length){o.poster=th[th.length-1].url;}
var ct=((pr.captions||{}).playerCaptionsTracklistRenderer||{}).captionTracks||[];ct.slice(0,30).forEach(function(c){var nm=c.name&&(c.name.simpleText||(c.name.runs&&c.name.runs[0]&&c.name.runs[0].text));o.tracks.push({kind:c.kind==='asr'?'asr':'subtitles',label:nm||'',lang:c.languageCode||'',src:c.baseUrl||'',yt:1});});}catch(e){}
var id=ytJson('ytInitialData');if(id){o.chapters=chapters(id);}}
try{o.perf=performance.getEntriesByType('resource').map(function(e){return e.name;}).filter(function(n){return n.indexOf('/api/timedtext')>=0;}).slice(-5);}catch(e){}
return o;}
function cues(v){var out=[];if(!v||!v.textTracks){return {tracks:out};}for(var i=0;i<v.textTracks.length&&i<20;i++){var tt=v.textTracks[i];if(tt.mode==='disabled'){tt.mode='hidden';}var list=[],cs=tt.cues;
if(cs){for(var j=0;j<cs.length&&j<20000;j++){var c=cs[j];list.push([c.startTime,c.endTime,String(c.text||'').slice(0,1000)]);}}out.push({kind:tt.kind||'',label:tt.label||'',lang:tt.language||'',cues:list});}return {tracks:out};}
function fetchIt(url){var root=d.documentElement;if(typeof url!=='string'||!/^https?:\/\//.test(url)){return;}root.setAttribute('data-n0te-fetch','…');
fetch(url,{credentials:'include'}).then(function(r){return r.text();}).then(function(t){root.setAttribute('data-n0te-fetch',t.length>8e6?'err:':'ok:'+t);}).catch(function(){root.setAttribute('data-n0te-fetch','err:');});}
function fetched(){var root=d.documentElement,s=root.getAttribute('data-n0te-fetch');if(s===null){return {state:'none'};}if(s==='…'){return {state:'busy'};}root.removeAttribute('data-n0te-fetch');return s.indexOf('ok:')===0?{state:'ok',text:s.slice(3)}:{state:'err'};}
var v=pick();
switch(cmd){
case 'play':if(v){var p=v.play();if(p&&p.catch){p.catch(function(){});}}break;
case 'pause':if(v){v.pause();}break;
case 'seek':if(v&&isFinite(arg)){v.currentTime=Math.max(0,arg);}break;
case 'skip':if(v&&isFinite(arg)){v.currentTime=Math.max(0,(v.currentTime||0)+arg);}break;
case 'rate':if(v&&isFinite(arg)&&arg>=0.25&&arg<=4){v.playbackRate=arg;}break;
case 'mute':if(v){var mp=d.getElementById('movie_player');try{if(mp&&mp.mute&&mp.unMute){if(arg){mp.mute();}else{mp.unMute();if(mp.getVolume&&mp.setVolume&&mp.getVolume()<5){mp.setVolume(100);}}}}catch(e){}var ub=d.querySelector('.ytp-unmute');if(!arg&&ub&&ub.offsetParent){try{ub.click();}catch(e){}}v.muted=!!arg;if(!arg&&v.volume<0.05){v.volume=1;}}break;
case 'show':if(v&&v.scrollIntoView){v.scrollIntoView({block:'center',inline:'center'});}break;
case 'grab':return JSON.stringify(grab(v,arg));
case 'thumb':return JSON.stringify(thumb(v));
case 'info':return JSON.stringify(info(v));
case 'cues':return JSON.stringify(cues(v));
case 'fetch':fetchIt(arg);break;
case 'fetched':return JSON.stringify(fetched());
}
return JSON.stringify(st(v));})"#;

/// What the player is asked.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    State,
    Play,
    Pause,
    Seek(f64),
    Skip(f64),
    Rate(f64),
    Mute(bool),
    Show,
    /// The frame as a JPEG at most this wide (0: as it is).
    Grab(u32),
    Thumb,
    Info,
    Cues,
    /// Fetch this address in the page (a caption file the page offers).
    Fetch(String),
    Fetched,
}

/// The call of [`PLAYER_JS`] for `cmd` (its argument as JSON data, never as code).
pub fn script(cmd: &Cmd) -> String {
    let num = |v: f64| if v.is_finite() { format!("{v}") } else { "0".into() };
    let (name, arg) = match cmd {
        Cmd::State => ("state", "null".to_string()),
        Cmd::Play => ("play", "null".into()),
        Cmd::Pause => ("pause", "null".into()),
        Cmd::Seek(t) => ("seek", num(t.clamp(0.0, MAX_TIME))),
        Cmd::Skip(dt) => ("skip", num(dt.clamp(-MAX_TIME, MAX_TIME))),
        Cmd::Rate(r) => ("rate", num(r.clamp(0.25, 4.0))),
        Cmd::Mute(m) => ("mute", m.to_string()),
        Cmd::Show => ("show", "null".into()),
        Cmd::Grab(w) => ("grab", w.to_string()),
        Cmd::Thumb => ("thumb", "null".into()),
        Cmd::Info => ("info", "null".into()),
        Cmd::Cues => ("cues", "null".into()),
        Cmd::Fetch(url) => ("fetch", serde_json::to_string(url).unwrap_or_else(|_| "null".into())),
        Cmd::Fetched => ("fetched", "null".into()),
    };
    format!("{PLAYER_JS}('{name}',{arg})")
}

/// A script's answer as JSON: engines hand it over as the JSON text, or as a JSON string of it.
fn answer(s: &str) -> Option<serde_json::Value> {
    if s.len() > 24 << 20 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(s.trim()).ok()?;
    match v {
        serde_json::Value::String(inner) => serde_json::from_str(&inner).ok(),
        v => Some(v),
    }
}

fn num(v: &serde_json::Value, k: &str) -> f64 {
    v.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite()).unwrap_or(0.0)
}

fn text(v: &serde_json::Value, k: &str, max: usize) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect::<String>().trim().to_string()
}

fn web(v: &serde_json::Value, k: &str) -> String {
    let s = text(v, k, 4096);
    if crate::webshare::is_web(&s) { s } else { String::new() }
}

/// What the player's video is doing ([`Cmd::State`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    /// The page has a video.
    pub ok: bool,
    /// Its time and duration (s; 0: not known).
    pub t: f64,
    pub duration: f64,
    pub paused: bool,
    pub rate: f64,
    pub ended: bool,
    pub muted: bool,
    /// Where it shows on the page (CSS px of the view: x, y, w, h).
    pub rect: [f32; 4],
    /// Its own size (px; 0 before it loaded).
    pub video_w: u32,
    pub video_h: u32,
    /// How far it loaded (HTMLMediaElement.readyState 0..4).
    pub ready: u8,
    pub url: String,
    pub title: String,
    /// How many videos the page has.
    pub count: u32,
    /// The view's size (CSS px).
    pub view_w: f32,
    pub view_h: f32,
    /// Players of other sites in the page (embedded YouTube, Vimeo …): web addresses.
    pub embeds: Vec<String>,
}

impl State {
    pub fn playing(&self) -> bool {
        self.ok && !self.paused && !self.ended
    }

    /// Its width per height (16:9 before it loaded).
    pub fn aspect(&self) -> f32 {
        if self.video_w > 0 && self.video_h > 0 {
            (self.video_w as f32 / self.video_h as f32).clamp(0.2, 5.0)
        } else if self.rect[2] > 1.0 && self.rect[3] > 1.0 {
            (self.rect[2] / self.rect[3]).clamp(0.2, 5.0)
        } else {
            16.0 / 9.0
        }
    }

    /// The part of the view the video's picture fills (CSS px: x, y, w, h), its black bars left
    /// off (the element may be wider or taller than its picture), kept inside the view; None
    /// while it isn't there or not in view.
    pub fn picture_rect(&self) -> Option<[f32; 4]> {
        let [x, y, w, h] = self.rect;
        if !self.ok || w < 8.0 || h < 8.0 {
            return None;
        }
        let a = self.aspect();
        let (pw, ph) = if w / h > a { (h * a, h) } else { (w, w / a) };
        let (px, py) = (x + (w - pw) / 2.0, y + (h - ph) / 2.0);
        let (vw, vh) = (if self.view_w > 0.0 { self.view_w } else { f32::MAX }, if self.view_h > 0.0 { self.view_h } else { f32::MAX });
        let (x0, y0, x1, y1) = (px.max(0.0), py.max(0.0), (px + pw).min(vw), (py + ph).min(vh));
        (x1 - x0 >= 8.0 && y1 - y0 >= 8.0).then_some([x0, y0, x1 - x0, y1 - y0])
    }
}

/// The answer to any command but grab/thumb/info/cues/fetched.
pub fn parse_state(s: &str) -> Option<State> {
    let v = answer(s)?;
    let rect = [num(&v, "x"), num(&v, "y"), num(&v, "w"), num(&v, "h")].map(|x| x.clamp(-1e6, 1e6) as f32);
    let embeds = v.get("emb").and_then(|e| e.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).filter(|s| crate::webshare::is_web(s) && s.len() <= 4096).take(5).map(str::to_string).collect()).unwrap_or_default();
    Some(State {
        ok: v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false),
        t: num(&v, "t").clamp(0.0, MAX_TIME),
        duration: num(&v, "d").clamp(0.0, MAX_TIME),
        paused: v.get("p").and_then(|x| x.as_bool()).unwrap_or(true),
        rate: { let r = num(&v, "r"); if r > 0.0 { r.clamp(0.0625, 16.0) } else { 1.0 } },
        ended: v.get("e").and_then(|x| x.as_bool()).unwrap_or(false),
        muted: v.get("m").and_then(|x| x.as_bool()).unwrap_or(false),
        rect,
        video_w: num(&v, "vw").clamp(0.0, 16384.0) as u32,
        video_h: num(&v, "vh").clamp(0.0, 16384.0) as u32,
        ready: num(&v, "ld").clamp(0.0, 4.0) as u8,
        url: text(&v, "url", 4096),
        title: text(&v, "title", super::MAX_TITLE),
        count: num(&v, "n").clamp(0.0, 1000.0) as u32,
        view_w: num(&v, "iw").clamp(0.0, 1e5) as f32,
        view_h: num(&v, "ih").clamp(0.0, 1e5) as f32,
        embeds,
    })
}

/// A caption track a page offers.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// "subtitles", "captions", "chapters", "asr" (YouTube's automatic ones) …
    pub kind: String,
    pub label: String,
    pub lang: String,
    /// Where its file is (a web address; "" none).
    pub src: String,
    /// One of YouTube's: ask for its JSON3 form ([`youtube_caption_url`]).
    pub youtube: bool,
}

/// What a page tells about its video ([`Cmd::Info`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Info {
    pub url: String,
    pub title: String,
    pub duration: f64,
    /// A picture of it (a web address).
    pub poster: String,
    pub description: String,
    pub chapters: Vec<super::Chapter>,
    pub tracks: Vec<Track>,
    /// Caption files the page loaded already (YouTube's own, with what it needs to answer).
    pub loaded: Vec<String>,
    pub embeds: Vec<String>,
}

/// The answer to [`Cmd::Info`].
pub fn parse_info(s: &str) -> Option<Info> {
    let v = answer(s)?;
    let duration = num(&v, "d").clamp(0.0, MAX_TIME);
    let mut tracks = Vec::new();
    for t in v.get("tracks").and_then(|x| x.as_array()).into_iter().flatten().take(30) {
        let src = web(t, "src");
        tracks.push(Track { kind: text(t, "kind", 20), label: text(t, "label", 100), lang: text(t, "lang", 20), src, youtube: t.get("yt").and_then(|x| x.as_i64()) == Some(1) });
    }
    let mut chapters = Vec::new();
    for c in v.get("chapters").and_then(|x| x.as_array()).into_iter().flatten().take(super::MAX_CHAPTERS * 2) {
        if let (Some(t), Some(title)) = (c.get(0).and_then(|x| x.as_f64()), c.get(1).and_then(|x| x.as_str())) {
            chapters.push(super::Chapter { t, title: title.to_string() });
        }
    }
    let strs = |k: &str, n: usize| v.get(k).and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).filter(|s| crate::webshare::is_web(s) && s.len() <= 8192).take(n).map(str::to_string).collect()).unwrap_or_default();
    let description = text(&v, "desc", 20_000);
    let mut chapters = super::tidy_chapters(chapters, duration);
    if chapters.is_empty() {
        chapters = super::captions::chapters_from_description(&description, duration);
    }
    Some(Info { url: web(&v, "url"), title: text(&v, "title", super::MAX_TITLE), duration, poster: web(&v, "poster"), description, chapters, tracks, loaded: strs("perf", 5), embeds: strs("emb", 5) })
}

/// The address of a YouTube caption track's JSON3 form.
pub fn youtube_caption_url(src: &str) -> String {
    let base: String = src.split('&').filter(|kv| !kv.starts_with("fmt=")).collect::<Vec<_>>().join("&");
    format!("{base}&fmt=json3")
}

/// The caption track to show: subtitles in `lang` (the app's language) by hand before automatic
/// ones, then German, English, then any; chapters tracks never.
pub fn best_track(tracks: &[Track], lang: &str) -> Option<usize> {
    let score = |t: &Track| {
        if t.kind == "chapters" || t.kind == "metadata" || t.src.is_empty() {
            return None;
        }
        let l = t.lang.to_lowercase();
        let lang_score = if l.starts_with(lang) { 3 } else if l.starts_with("de") { 2 } else if l.starts_with("en") { 1 } else { 0 };
        Some(lang_score * 2 + i32::from(t.kind != "asr"))
    };
    tracks.iter().enumerate().filter_map(|(i, t)| score(t).map(|s| (s, i))).max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1))).map(|(_, i)| i)
}

/// The answer to [`Cmd::Cues`]: per text track (kind, label, language, cues).
pub fn parse_cues(s: &str) -> Vec<(Track, Vec<super::captions::Cue>)> {
    let Some(v) = answer(s) else { return Vec::new() };
    let mut out = Vec::new();
    for t in v.get("tracks").and_then(|x| x.as_array()).into_iter().flatten().take(20) {
        let track = Track { kind: text(t, "kind", 20), label: text(t, "label", 100), lang: text(t, "lang", 20), src: String::new(), youtube: false };
        let mut cues = Vec::new();
        for c in t.get("cues").and_then(|x| x.as_array()).into_iter().flatten().take(super::captions::MAX_CUES) {
            let (Some(a), Some(b), Some(txt)) = (c.get(0).and_then(|x| x.as_f64()), c.get(1).and_then(|x| x.as_f64()), c.get(2).and_then(|x| x.as_str())) else { continue };
            let txt = super::captions::plain(txt);
            if a.is_finite() && b.is_finite() && !txt.is_empty() {
                cues.push(super::captions::Cue { start: a, end: b, text: txt });
            }
        }
        out.push((track, super::captions::tidy(cues)));
    }
    out
}

/// The answer to [`Cmd::Fetched`]: None while it runs (or nothing was asked), Some(Err) when it
/// failed, Some(Ok(text)) once.
pub fn parse_fetched(s: &str) -> Option<Result<String, ()>> {
    let v = answer(s)?;
    match v.get("state").and_then(|x| x.as_str()) {
        Some("ok") => Some(Ok(v.get("text").and_then(|x| x.as_str()).unwrap_or("").chars().take(super::captions::MAX_INPUT).collect())),
        Some("err") => Some(Err(())),
        _ => None,
    }
}

/// A frame of the video ([`Cmd::Grab`]): a JPEG, its size and time.
#[derive(Debug, Clone, PartialEq)]
pub struct Grab {
    pub jpeg: Vec<u8>,
    pub w: u32,
    pub h: u32,
    pub t: f64,
}

/// The largest frame taken (bytes of JPEG).
pub const MAX_GRAB: usize = 12 << 20;

/// The answer to [`Cmd::Grab`]: Ok(frame), or Err(time) when the page's video may not be read
/// (another site's video: the app takes a picture of the view instead).
pub fn parse_grab(s: &str) -> Result<Grab, Option<f64>> {
    let v = answer(s).ok_or(None)?;
    let t = v.get("t").and_then(|x| x.as_f64()).filter(|x| x.is_finite()).map(|x| x.clamp(0.0, MAX_TIME));
    if v.get("ok").and_then(|x| x.as_bool()) != Some(true) {
        return Err(t);
    }
    let data = v.get("data").and_then(|x| x.as_str()).ok_or(t)?;
    let b64 = data.strip_prefix("data:image/jpeg;base64,").ok_or(t)?;
    if b64.len() > MAX_GRAB * 4 / 3 + 8 {
        return Err(t);
    }
    let jpeg = base64(b64).ok_or(t)?;
    if !jpeg.starts_with(&[0xff, 0xd8]) {
        return Err(t);
    }
    let (w, h) = (num(&v, "w").clamp(0.0, 16384.0) as u32, num(&v, "h").clamp(0.0, 16384.0) as u32);
    if w == 0 || h == 0 {
        return Err(t);
    }
    Ok(Grab { jpeg, w, h, t: t.unwrap_or(0.0) })
}

/// The answer to [`Cmd::Thumb`]: the time and the grey cells.
pub fn parse_thumb(s: &str) -> Option<(f64, Vec<u8>)> {
    let v = answer(s)?;
    if v.get("ok").and_then(|x| x.as_bool()) != Some(true) {
        return None;
    }
    let g: Vec<u8> = v.get("g")?.as_array()?.iter().map(|x| x.as_f64().unwrap_or(0.0).clamp(0.0, 255.0) as u8).collect();
    (g.len() == super::slides::THUMB_W * super::slides::THUMB_H).then(|| (num(&v, "t").clamp(0.0, MAX_TIME), g))
}

/// Standard base64 (padding optional) to bytes.
pub fn base64(s: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    }
    let bytes: Vec<u8> = s.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    let body = bytes.strip_suffix(b"==").or_else(|| bytes.strip_suffix(b"=")).unwrap_or(&bytes);
    let mut out = Vec::with_capacity(body.len() * 3 / 4);
    for chunk in body.chunks(4) {
        if chunk.len() == 1 {
            return None;
        }
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= val(*c)? << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Some(out)
}

// --- n0te's own player page (local files) ----------------------------------------------------------

/// The page that plays a local file: its `<video>` fills it, black around; the file is at
/// `video` beside it (the app serves both: desktop from 127.0.0.1 with a secret path, Android
/// from an address its web view answers itself). Nothing of the file's name or title goes into
/// it.
pub const PLAYER_HTML: &str = "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>n0te</title><style>html,body{margin:0;height:100%;background:#000;overflow:hidden}video{position:fixed;left:0;top:0;width:100%;height:100%;object-fit:contain;background:#000}</style></head><body><video src=\"video\" playsinline preload=\"auto\"></video></body></html>";

/// The bytes asked for by a `Range` header of a file `len` bytes long: Ok(None) the whole file,
/// Ok(Some((first, last))) a part (inclusive), Err(()) a range that can't be given (416).
#[allow(clippy::result_unit_err)]
pub fn byte_range(header: Option<&str>, len: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(h) = header.map(str::trim).filter(|h| !h.is_empty()) else { return Ok(None) };
    let Some(spec) = h.strip_prefix("bytes=") else { return Ok(None) };
    // Only the first range of a list.
    let spec = spec.split(',').next().unwrap_or("").trim();
    let (a, b) = spec.split_once('-').ok_or(())?;
    if len == 0 {
        return Err(());
    }
    let (a, b) = (a.trim(), b.trim());
    if a.is_empty() {
        let n: u64 = b.parse().map_err(|_| ())?;
        if n == 0 {
            return Err(());
        }
        return Ok(Some((len.saturating_sub(n), len - 1)));
    }
    let first: u64 = a.parse().map_err(|_| ())?;
    if first >= len {
        return Err(());
    }
    let last = if b.is_empty() { len - 1 } else { b.parse::<u64>().map_err(|_| ())?.min(len - 1) };
    if last < first {
        return Err(());
    }
    Ok(Some((first, last)))
}

/// The type a video file is served as, from its name.
pub fn mime_of(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "ogv" | "ogg" => "video/ogg",
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "opus" => "audio/ogg",
        _ => "video/mp4",
    }
}

/// Whether a file name looks like a video (or sound) n0te can play.
pub fn is_video_name(name: &str) -> bool {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(ext.as_str(), "mp4" | "m4v" | "webm" | "mkv" | "mov" | "ogv" | "m4a" | "mp3" | "opus" | "ogg")
}

// --- the A–B loop --------------------------------------------------------------------------------

/// "Stelle wiederholen": A and B set, the video goes back to A whenever it reaches B.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AbLoop {
    pub a: Option<f64>,
    pub b: Option<f64>,
}

/// A loop is at least this long (s).
pub const MIN_LOOP: f64 = 0.5;

impl AbLoop {
    /// A at `t` (a B before it goes).
    pub fn set_a(&mut self, t: f64) {
        if !t.is_finite() {
            return;
        }
        self.a = Some(t.max(0.0));
        if self.b.is_some_and(|b| b < t + MIN_LOOP) {
            self.b = None;
        }
    }

    /// B at `t`: without A, A is set at the start; a B too close after A (or before it) swaps
    /// them, or is ignored when they'd be closer than [`MIN_LOOP`].
    pub fn set_b(&mut self, t: f64) {
        if !t.is_finite() {
            return;
        }
        let a = self.a.unwrap_or(0.0);
        let (a, b) = if t < a { (t.max(0.0), a) } else { (a, t) };
        if b - a < MIN_LOOP {
            return;
        }
        self.a = Some(a);
        self.b = Some(b);
    }

    pub fn clear(&mut self) {
        *self = AbLoop::default();
    }

    /// The loop when both ends are set.
    pub fn active(&self) -> Option<(f64, f64)> {
        Some((self.a?, self.b?))
    }

    /// Where to seek at video time `t`: back to A once B is reached (or the video ended in it).
    pub fn check(&self, t: f64, ended: bool) -> Option<f64> {
        let (a, b) = self.active()?;
        (t >= b - 0.05 || (ended && t >= a)).then_some(a)
    }
}

// --- pausing while the pen writes ----------------------------------------------------------------

/// The video resumes this long after the pen was lifted (ms).
pub const RESUME_AFTER_MS: f64 = 1500.0;
/// … this far back (s; the setting's default).
pub const RESUME_BACK_S: f64 = 2.0;

/// "Pause beim Schreiben": the pen down pauses a playing video; a moment after it is lifted the
/// video goes on, a little before where it paused.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PenPause {
    /// The pen paused it (and it is to go on).
    paused: bool,
    down: bool,
    up_at: Option<f64>,
}

impl PenPause {
    /// The pen touched the page at `now` (ms): true when the video is to pause now.
    pub fn pen_down(&mut self, playing: bool) -> bool {
        self.down = true;
        if playing && !self.paused {
            self.paused = true;
            return true;
        }
        false
    }

    /// The pen was lifted at `now_ms`.
    pub fn pen_up(&mut self, now_ms: f64) {
        self.down = false;
        self.up_at = Some(now_ms);
    }

    /// Whether the pen holds the video paused.
    pub fn holding(&self) -> bool {
        self.paused
    }

    /// The person played, paused or sought themselves: the pen lets go.
    pub fn forget(&mut self) {
        self.paused = false;
    }

    /// At `now_ms`: Some(how far back to go, s) when the video is to go on now.
    pub fn tick(&mut self, now_ms: f64, back_s: f64) -> Option<f64> {
        if !self.paused || self.down {
            return None;
        }
        let up = self.up_at?;
        if now_ms - up < RESUME_AFTER_MS {
            return None;
        }
        self.paused = false;
        Some(if back_s.is_finite() { back_s.clamp(0.0, 30.0) } else { RESUME_BACK_S })
    }
}

// --- watching together ---------------------------------------------------------------------------

/// "Gemeinsam schauen": what the one who steers the video tells everyone in the notebook (sync
/// `Live::Watch`). Each device plays its own copy (the page, or its local file) and follows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Watch {
    pub notebook: String,
    /// The video (id in the notebook), its page (for devices that don't have it yet) and title.
    pub video: String,
    pub url: String,
    pub title: String,
    /// Watching together is on (off: everyone's player is their own again).
    pub on: bool,
    pub playing: bool,
    /// Its time when this was sent (s) and its speed.
    pub t: f64,
    pub rate: f64,
    /// Guests may steer too (the owner decides; "Gäste dürfen steuern").
    pub guests_steer: bool,
    /// Counts up with every message of the sender (an older one arriving late is ignored).
    pub seq: u64,
}

/// Messages a second at most from one sender (the rest is dropped).
pub const WATCH_PER_S: u32 = 8;

impl Watch {
    /// A message from another device made safe: sizes and numbers within limits.
    pub fn clamped(mut self) -> Watch {
        self.notebook = self.notebook.chars().take(64).collect();
        self.video = self.video.chars().take(64).collect();
        self.url = if crate::webshare::is_web(&self.url) && self.url.len() <= 4096 { self.url } else { String::new() };
        self.title = self.title.chars().filter(|c| !c.is_control()).take(super::MAX_TITLE).collect();
        self.t = if self.t.is_finite() { self.t.clamp(0.0, MAX_TIME) } else { 0.0 };
        self.rate = if self.rate.is_finite() && self.rate > 0.0 { self.rate.clamp(0.25, 4.0) } else { 1.0 };
        self
    }
}

/// Followers seek when they are more than this far off (s).
pub const DRIFT_S: f64 = 1.0;

/// Where a follower should be: the leader was at `t` (playing or not, at `rate`) `since_ms` ago.
pub fn expected(t: f64, playing: bool, rate: f64, since_ms: f64) -> f64 {
    if playing { t + since_ms.max(0.0) / 1000.0 * rate } else { t }
}

/// A follower at `local_t`: where to seek to follow the leader (None: close enough, within
/// [`DRIFT_S`]).
pub fn drift_seek(local_t: f64, t: f64, playing: bool, rate: f64, since_ms: f64) -> Option<f64> {
    let want = expected(t, playing, rate, since_ms).clamp(0.0, MAX_TIME);
    ((local_t - want).abs() > DRIFT_S).then_some(want)
}

// --- the videos of a page (0.52.0) ------------------------------------------------------------

/// n0te's script for the browser's page: the videos in it, for "Video herunterladen" and "Im
/// Mini-Player" to offer when there are several. JSON `{url,title,v:[…]}`, each `{k:'own',i,src,
/// poster,d,w,h,y,t,p}` (a `<video>` of the page or a frame of the same site: its number among
/// them as the player's script counts, its file when it is one on the web — or the page about
/// its file, MediaWiki's `resource`, where the page took its sources away) or `{k:'embed',url,w,
/// h,y,t}` (a player of another site: YouTube, Vimeo …). Only what shows (at least 120 × 68
/// CSS px) — ads and previews are small or hidden — but the largest video when none does.
pub const PAGE_VIDEOS_JS: &str = r#"(function(){
var d=document,w=window,out=[],seen={},sy=w.scrollY||0;
function vids(){var o=[].slice.call(d.querySelectorAll('video'));var fs=d.querySelectorAll('iframe');for(var i=0;i<fs.length&&i<20;i++){try{var fd=fs[i].contentDocument;if(fd){[].forEach.call(fd.querySelectorAll('video'),function(v){o.push(v);});}}catch(e){}}return o;}
function cap(v){var t=v.getAttribute('aria-label')||v.getAttribute('title')||'';if(!t&&v.closest){var f=v.closest('figure');var c=f&&f.querySelector('figcaption');if(c){t=c.textContent||'';}}return String(t).replace(/\s+/g,' ').trim().slice(0,200);}
var vs=vids(),big=null,bs=0;
for(var i=0;i<vs.length;i++){var v=vs[i],r=v.getBoundingClientRect(),a=r.width*r.height;
var src=v.currentSrc||v.src||'';if(!src){var so=v.querySelector('source[src]');if(so){src=so.src;}}if(!src){src=v.getAttribute('resource')||'';}
var o={k:'own',i:i,src:/^https?:/i.test(src)?src:'',poster:/^https?:/i.test(v.poster||'')?v.poster:'',d:isFinite(v.duration)?v.duration:0,w:Math.round(r.width),h:Math.round(r.height),y:Math.round(r.top+sy),t:cap(v),p:!v.paused&&!v.ended};
if(a>bs){bs=a;big=o;}if(r.width>=120&&r.height>=68){out.push(o);}}
if(!out.length&&big){out.push(big);}
var re=/youtube(-nocookie)?\.com\/embed\/|player\.vimeo\.com\/video\/|dailymotion\.com\/embed\/|\/embed|\/video|\/media|\/player/i;
[].forEach.call(d.querySelectorAll('iframe[src]'),function(f){var s=f.src||'';if(out.length>=40||!re.test(s)||seen[s]){return;}var r=f.getBoundingClientRect();if(r.width<120||r.height<68){return;}seen[s]=1;
out.push({k:'embed',url:s,w:Math.round(r.width),h:Math.round(r.height),y:Math.round(r.top+sy),t:String(f.getAttribute('title')||'').trim().slice(0,200)});});
[].forEach.call(d.querySelectorAll('lite-youtube[videoid]'),function(f){var id=f.getAttribute('videoid')||'';if(out.length>=40||!/^[\w-]{11}$/.test(id)){return;}var r=f.getBoundingClientRect();
out.push({k:'embed',url:'https://www.youtube.com/watch?v='+id,w:Math.round(r.width),h:Math.round(r.height),y:Math.round(r.top+sy),t:String(f.getAttribute('playlabel')||f.getAttribute('title')||'').trim().slice(0,200)});});
return JSON.stringify({url:location.href,title:d.title,v:out});})()"#;

/// Where a video of a page is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageVideoKind {
    /// A `<video>` of the page itself.
    Own,
    /// A player of another site in it (YouTube, Vimeo …).
    Embed,
}

/// A video on the browser's page ([`PAGE_VIDEOS_JS`]).
#[derive(Debug, Clone, PartialEq)]
pub struct PageVideo {
    pub kind: PageVideoKind,
    /// What it is called where the page says so ("" not known: the apps say "Video 2").
    pub title: String,
    /// Seconds (0: not known).
    pub duration: f64,
    /// Its size on the page (CSS px).
    pub w: u32,
    pub h: u32,
    /// It plays now (the one offered first).
    pub playing: bool,
    /// What the mini player opens: the page with `#n0te-video=k` (its own video k, the player's
    /// script picks it), or the other site's video (YouTube's watch page).
    pub player_url: String,
    /// What yt-dlp is given: the file itself when the page names one, the other site's video,
    /// else the page.
    pub download_url: String,
    /// The site it comes from ("youtube.com").
    pub host: String,
}

impl PageVideo {
    /// A picture of it from YouTube (its thumbnail), when it is one of YouTube's.
    pub fn youtube_thumb(&self) -> Option<String> {
        super::youtube_id(&self.player_url).map(|id| format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"))
    }
}

/// The page `page` with the hint that its own video `k` is meant (the player's script picks it).
pub fn hinted(page: &str, k: u32) -> String {
    let base = page.trim().split('#').next().unwrap_or("");
    format!("{base}#n0te-video={k}")
}

/// Which own video an address means (`#n0te-video=k`).
pub fn hint_of(url: &str) -> Option<u32> {
    let frag = url.trim().split_once('#')?.1;
    frag.split('&').find_map(|kv| kv.strip_prefix("n0te-video=")).and_then(|k| k.parse().ok()).filter(|k| *k < 1000)
}

/// Where yt-dlp best gets a video file a page names: a Wikipedia file page (`/wiki/File:…`,
/// `/wiki/Datei:…`) as Wikimedia Commons' (Wikipedia's own refuses yt-dlp's generic requests;
/// Commons has its extractor, and videos are kept there); anything else as it is.
pub fn media_page(url: &str) -> String {
    let u = url.trim();
    let Some(rest) = u.strip_prefix("https://").or_else(|| u.strip_prefix("http://")) else { return u.to_string() };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let path = path.split(['?', '#']).next().unwrap_or("");
    if !host.to_ascii_lowercase().ends_with(".wikipedia.org") {
        return u.to_string();
    }
    let Some(page) = path.strip_prefix("wiki/") else { return u.to_string() };
    let Some((_, name)) = page.split_once(':') else { return u.to_string() };
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if name.is_empty() || name.contains('/') || !["ogv", "ogg", "webm", "mp4", "mpg", "mpeg", "mov", "oga", "opus", "mp3", "wav", "flac"].contains(&ext.as_str()) {
        return u.to_string();
    }
    format!("https://commons.wikimedia.org/wiki/File:{name}")
}

fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or("", |(_, r)| r);
    let h = rest.split(['/', '?', '#']).next().unwrap_or("");
    let h = h.rsplit_once('@').map_or(h, |(_, h)| h).split(':').next().unwrap_or("").to_ascii_lowercase();
    h.strip_prefix("www.").map(str::to_string).unwrap_or(h)
}

/// The most videos of a page offered.
pub const PAGE_VIDEOS_MAX: usize = 30;

/// The answer of [`PAGE_VIDEOS_JS`] (untrusted): the page's videos top to bottom, the same one
/// once. The page `page` is the address the browser shows (the script's own is taken only when
/// it is the same site). A YouTube video page is one video: itself.
pub fn parse_page_videos(s: &str, page: &str) -> Vec<PageVideo> {
    let page = page.trim();
    if !crate::webshare::is_web(page) {
        return Vec::new();
    }
    let host = host_of(page);
    if super::youtube_id(page).is_some() {
        return vec![PageVideo { kind: PageVideoKind::Own, title: String::new(), duration: 0.0, w: 0, h: 0, playing: true, player_url: super::canonical(page), download_url: super::canonical(page), host }];
    }
    let Some(v) = answer(s) else { return Vec::new() };
    let Some(list) = v.get("v").and_then(|x| x.as_array()) else { return Vec::new() };
    let mut found: Vec<(f64, PageVideo)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for o in list.iter().take(60) {
        let (w, h) = (num(o, "w").clamp(0.0, 1e5) as u32, num(o, "h").clamp(0.0, 1e5) as u32);
        let y = num(o, "y").clamp(-1e7, 1e7);
        let title = text(o, "t", super::MAX_TITLE);
        let it = match o.get("k").and_then(|x| x.as_str()) {
            Some("own") => {
                let k = num(o, "i").clamp(0.0, 999.0) as u32;
                let src = media_page(&web(o, "src"));
                // The file itself (not when it is the page: a page that is only a video).
                let download_url = if !src.is_empty() && src != page { src } else { page.split('#').next().unwrap_or(page).to_string() };
                PageVideo { kind: PageVideoKind::Own, title, duration: num(o, "d").clamp(0.0, MAX_TIME), w, h, playing: o.get("p").and_then(|x| x.as_bool()).unwrap_or(false), player_url: hinted(page, k), download_url, host: host.clone() }
            }
            Some("embed") => {
                let url = web(o, "url");
                if url.is_empty() {
                    continue;
                }
                let c = super::canonical(&url);
                let c = if c.is_empty() { url } else { c };
                PageVideo { kind: PageVideoKind::Embed, title, duration: 0.0, w, h, playing: false, player_url: c.clone(), download_url: c.clone(), host: host_of(&c) }
            }
            _ => continue,
        };
        if !seen.insert(it.player_url.clone()) {
            continue;
        }
        found.push((y, it));
        if found.len() >= PAGE_VIDEOS_MAX {
            break;
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, v)| v).collect()
}

// --- sound -------------------------------------------------------------------------------------

/// Sound in the mini player: a page that muted its video by itself (YouTube plays muted when it
/// starts on its own) is unmuted; what the person chose (n0te's sound button) stays. A few tries
/// a little apart: the page may answer late.
#[derive(Debug, Clone, Default)]
pub struct Sound {
    /// Muted by the person (n0te's button): left so.
    pub user_muted: bool,
    tries: u8,
    last_ms: f64,
}

/// How many times n0te unmutes a page that mutes itself again.
pub const SOUND_TRIES: u8 = 4;
/// How long between two tries (ms).
pub const SOUND_EVERY_MS: f64 = 1500.0;

impl Sound {
    /// The person pressed the sound button: muted or not from now on.
    pub fn user(&mut self, muted: bool) {
        self.user_muted = muted;
    }

    /// The player's state heard at `now_ms`: true when n0te is to unmute it now.
    pub fn check(&mut self, s: &State, now_ms: f64) -> bool {
        if !s.ok || !s.muted || self.user_muted || self.tries >= SOUND_TRIES || (self.tries > 0 && now_ms - self.last_ms < SOUND_EVERY_MS) {
            return false;
        }
        self.tries += 1;
        self.last_ms = now_ms;
        true
    }

    /// Another video opened: everything from the start (the person's choice stays).
    pub fn reset(&mut self) {
        self.tries = 0;
        self.last_ms = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speeds_step_and_read_well() {
        assert_eq!(next_speed(1.0, true), 1.25);
        assert_eq!(next_speed(2.0, true), 2.0);
        assert_eq!(next_speed(1.0, false), 0.75);
        assert_eq!(next_speed(0.5, false), 0.5);
        assert_eq!(next_speed(1.1, true), 1.25);
        assert_eq!(speed_label(1.0), "1×");
        assert_eq!(speed_label(1.5), "1,5×");
        assert_eq!(speed_label(0.75), "0,75×");
    }

    #[test]
    fn scripts_take_their_arguments_as_data() {
        let s = script(&Cmd::Seek(12.5));
        assert!(s.ends_with("('seek',12.5)"), "{s}");
        assert!(script(&Cmd::Seek(f64::NAN)).ends_with("('seek',0)"));
        assert!(script(&Cmd::Rate(9.0)).ends_with("('rate',4)"));
        let f = script(&Cmd::Fetch("https://x.test/a'b\"c</script>".into()));
        assert!(f.ends_with(r#"('fetch',"https://x.test/a'b\"c</script>")"#), "{f}");
        assert!(s.starts_with("(function(cmd,arg){"));
    }

    #[test]
    fn the_state_is_read_with_limits() {
        let s = parse_state(r#""{\"ok\":true,\"t\":12.5,\"d\":600,\"p\":false,\"r\":1.5,\"e\":false,\"x\":10,\"y\":20,\"w\":640,\"h\":480,\"vw\":1920,\"vh\":1080,\"ld\":4,\"url\":\"https://x.test/v\",\"title\":\"T\\u0007itel\",\"n\":2,\"iw\":1280,\"ih\":800,\"emb\":[\"javascript:alert(1)\",\"https://www.youtube.com/embed/abcdefghijk\"]}""#).unwrap();
        assert!(s.playing());
        assert_eq!((s.t, s.duration, s.rate, s.video_w, s.count, s.title.as_str()), (12.5, 600.0, 1.5, 1920, 2, "Titel"));
        assert_eq!(s.embeds, vec!["https://www.youtube.com/embed/abcdefghijk".to_string()]);
        // 640 × 480 element, 16:9 picture: bars above and below.
        assert_eq!(s.picture_rect(), Some([10.0, 20.0 + 60.0, 640.0, 360.0]));
        let bad = parse_state(r#"{"ok":true,"t":-5,"r":-1,"vw":1e12,"x":"no"}"#).unwrap();
        assert_eq!((bad.t, bad.rate, bad.video_w, bad.rect[0]), (0.0, 1.0, 16384, 0.0));
        assert!(bad.picture_rect().is_none());
        assert!(parse_state("nonsense").is_none());
        let none = parse_state(r#"{"ok":false,"n":0}"#).unwrap();
        assert!(!none.playing() && none.paused);
    }

    #[test]
    fn page_info_tracks_and_captions_are_read_defensively() {
        let info = parse_info(r#"{"url":"https://www.youtube.com/watch?v=abcdefghijk","title":"Analysis 1","d":3600,"poster":"file:///etc/passwd","desc":"0:00 Start\n10:00 Mitte\n20:00 Ende","chapters":[],
            "tracks":[{"kind":"asr","lang":"de","src":"https://www.youtube.com/api/timedtext?v=x&lang=de&fmt=srv3","yt":1},{"kind":"subtitles","lang":"en","src":"https://www.youtube.com/api/timedtext?v=x&lang=en","yt":1},{"kind":"subtitles","lang":"de","src":"javascript:x"}],
            "perf":["https://www.youtube.com/api/timedtext?pot=1","data:x"]}"#).unwrap();
        assert_eq!((info.title.as_str(), info.duration, info.poster.as_str()), ("Analysis 1", 3600.0, ""));
        assert_eq!(info.chapters.len(), 3, "from the description");
        assert_eq!(info.tracks.len(), 3);
        assert_eq!(info.tracks[2].src, "", "not a web address");
        assert_eq!(info.loaded.len(), 1);
        // German first (the automatic one beats English subtitles), never one without a file.
        assert_eq!(best_track(&info.tracks, "de"), Some(0));
        assert_eq!(best_track(&info.tracks, "en"), Some(1));
        assert_eq!(best_track(&[], "de"), None);
        assert_eq!(youtube_caption_url(&info.tracks[0].src), "https://www.youtube.com/api/timedtext?v=x&lang=de&fmt=json3");
        let cues = parse_cues(r#"{"tracks":[{"kind":"subtitles","lang":"de","cues":[[1,2,"<b>Hallo</b>"],[3,"x","y"],[4,5,""]]}]}"#);
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].1.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), vec!["Hallo"]);
        assert_eq!(parse_fetched(r#"{"state":"busy"}"#), None);
        assert_eq!(parse_fetched(r#"{"state":"err"}"#), Some(Err(())));
        assert_eq!(parse_fetched(r#"{"state":"ok","text":"WEBVTT"}"#), Some(Ok("WEBVTT".into())));
    }

    #[test]
    fn frames_come_as_jpeg_or_say_why_not() {
        // A tiny "JPEG": the start marker is enough here.
        let ok = r#"{"ok":true,"w":2,"h":1,"t":3.5,"data":"data:image/jpeg;base64,/9j/AA=="}"#;
        assert_eq!(parse_grab(ok), Ok(Grab { jpeg: vec![0xff, 0xd8, 0xff, 0x00], w: 2, h: 1, t: 3.5 }));
        assert_eq!(parse_grab(r#"{"ok":false,"why":"tainted","t":7}"#), Err(Some(7.0)));
        assert_eq!(parse_grab(r#"{"ok":true,"w":2,"h":1,"data":"data:image/png;base64,AAAA"}"#), Err(None));
        assert_eq!(parse_grab(r#"{"ok":true,"w":2,"h":1,"data":"data:image/jpeg;base64,AAAA"}"#), Err(None), "not a JPEG");
        assert_eq!(parse_grab("x"), Err(None));
        let g: Vec<u32> = (0..576).collect();
        let t = parse_thumb(&serde_json::json!({"ok": true, "t": 4, "g": g}).to_string()).unwrap();
        assert_eq!((t.0, t.1[1], t.1[575]), (4.0, 1, 255));
        assert!(parse_thumb(r#"{"ok":true,"t":1,"g":[1,2]}"#).is_none());
        assert_eq!(base64("aGVsbG8"), Some(b"hello".to_vec()));
        assert!(base64("a$").is_none());
    }

    #[test]
    fn ranges_are_served_as_asked_or_refused() {
        assert_eq!(byte_range(None, 100), Ok(None));
        assert_eq!(byte_range(Some("bytes=0-"), 100), Ok(Some((0, 99))));
        assert_eq!(byte_range(Some("bytes=10-19"), 100), Ok(Some((10, 19))));
        assert_eq!(byte_range(Some("bytes=90-200"), 100), Ok(Some((90, 99))));
        assert_eq!(byte_range(Some("bytes=-10"), 100), Ok(Some((90, 99))));
        assert_eq!(byte_range(Some("bytes=-500"), 100), Ok(Some((0, 99))));
        assert_eq!(byte_range(Some("bytes=0-1, 5-6"), 100), Ok(Some((0, 1))));
        assert_eq!(byte_range(Some("bytes=100-"), 100), Err(()));
        assert_eq!(byte_range(Some("bytes=5-2"), 100), Err(()));
        assert_eq!(byte_range(Some("bytes=x-y"), 100), Err(()));
        assert_eq!(byte_range(Some("bytes=-0"), 100), Err(()));
        assert_eq!(byte_range(Some("items=1-2"), 100), Ok(None));
        assert_eq!(byte_range(Some("bytes=0-"), 0), Err(()));
        assert_eq!(mime_of("Vorlesung.WEBM"), "video/webm");
        assert!(is_video_name("a.mp4") && !is_video_name("a.pdf"));
    }

    #[test]
    fn the_loop_goes_back_from_b_to_a() {
        let mut l = AbLoop::default();
        assert_eq!(l.check(5.0, false), None);
        l.set_b(20.0);
        assert_eq!(l.active(), Some((0.0, 20.0)), "B without A loops from the start");
        l.set_a(10.0);
        assert_eq!(l.active(), Some((10.0, 20.0)));
        assert_eq!(l.check(15.0, false), None);
        assert_eq!(l.check(19.97, false), Some(10.0));
        assert_eq!(l.check(5.0, false), None, "before A it just plays");
        assert_eq!(l.check(15.0, true), Some(10.0), "ended inside");
        // B before A swaps them; too short is ignored; A past B drops B.
        l.set_b(4.0);
        assert_eq!(l.active(), Some((4.0, 10.0)));
        l.set_b(4.2);
        assert_eq!(l.active(), Some((4.0, 10.0)));
        l.set_a(12.0);
        assert_eq!((l.a, l.b), (Some(12.0), None));
        l.set_a(f64::NAN);
        l.clear();
        assert_eq!(l.active(), None);
    }

    #[test]
    fn the_pen_pauses_and_lets_go() {
        let mut p = PenPause::default();
        assert!(!p.pen_down(false), "nothing playing");
        p.pen_up(0.0);
        assert_eq!(p.tick(5000.0, 2.0), None);
        assert!(p.pen_down(true));
        assert!(p.holding());
        assert!(!p.pen_down(false), "paused already");
        p.pen_up(1000.0);
        assert_eq!(p.tick(2000.0, 2.0), None, "too soon");
        assert!(!p.pen_down(false));
        p.pen_up(2200.0);
        assert_eq!(p.tick(3600.0, 2.0), None);
        assert_eq!(p.tick(3700.0, 2.0), Some(2.0));
        assert!(!p.holding());
        assert_eq!(p.tick(9000.0, 2.0), None, "once");
        assert!(p.pen_down(true));
        p.forget();
        p.pen_up(0.0);
        assert_eq!(p.tick(9000.0, 2.0), None, "the person took over");
    }

    #[test]
    fn followers_correct_their_drift() {
        assert_eq!(expected(10.0, true, 2.0, 1500.0), 13.0);
        assert_eq!(expected(10.0, false, 2.0, 1500.0), 10.0);
        assert_eq!(drift_seek(10.5, 10.0, false, 1.0, 0.0), None);
        assert_eq!(drift_seek(12.0, 10.0, false, 1.0, 0.0), Some(10.0));
        assert_eq!(drift_seek(10.0, 10.0, true, 1.0, 3000.0), Some(13.0));
        assert_eq!(drift_seek(12.6, 10.0, true, 1.0, 3000.0), None);
        let w = Watch { notebook: "n".repeat(500), url: "javascript:x".into(), title: "a\u{0}b".into(), t: f64::NAN, rate: 99.0, ..Watch::default() }.clamped();
        assert_eq!((w.notebook.len(), w.url.as_str(), w.title.as_str(), w.t, w.rate), (64, "", "ab", 0.0, 4.0));
    }
    #[test]
    fn a_page_with_several_videos_lists_them_top_to_bottom() {
        let page = "https://schule.example/kurs/7?x=1#oben";
        let js = r#"{"url":"https://schule.example/kurs/7","title":"Kurs","v":[
            {"k":"own","i":2,"src":"blob:https://schule.example/abc","d":95.5,"w":640,"h":360,"y":900,"t":"Versuch 2","p":false},
            {"k":"own","i":0,"src":"https://cdn.example/v1.mp4","d":30,"w":640,"h":360,"y":100,"t":"","p":true},
            {"k":"embed","url":"https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?rel=0","w":560,"h":315,"y":500,"t":"Erklärvideo"},
            {"k":"embed","url":"https://www.youtube.com/embed/dQw4w9WgXcQ","w":560,"h":315,"y":700,"t":"dasselbe"},
            {"k":"embed","url":"javascript:alert(1)","w":560,"h":315,"y":10},
            {"k":"what","url":"https://x.example"}]}"#;
        let v = parse_page_videos(js, page);
        assert_eq!(v.len(), 3, "{v:?}");
        assert_eq!((v[0].kind, v[0].download_url.as_str(), v[0].player_url.as_str(), v[0].playing), (PageVideoKind::Own, "https://cdn.example/v1.mp4", "https://schule.example/kurs/7?x=1#n0te-video=0", true));
        assert_eq!((v[1].kind, v[1].player_url.as_str(), v[1].host.as_str(), v[1].title.as_str()), (PageVideoKind::Embed, "https://www.youtube.com/watch?v=dQw4w9WgXcQ", "youtube.com", "Erklärvideo"));
        assert_eq!(v[1].youtube_thumb().as_deref(), Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg"));
        // A video the page streams (blob): yt-dlp gets the page; the player its number.
        assert_eq!((v[2].download_url.as_str(), v[2].player_url.as_str(), v[2].duration), ("https://schule.example/kurs/7?x=1", "https://schule.example/kurs/7?x=1#n0te-video=2", 95.5));
        assert_eq!(super::super::canonical(&v[2].player_url), "https://schule.example/kurs/7?x=1#n0te-video=2");
        assert_eq!(super::super::link_at(&v[2].player_url, 75.0), "https://schule.example/kurs/7?x=1#n0te-video=2&t=75");
        assert_eq!(super::super::time_in_url("https://schule.example/kurs/7?x=1#n0te-video=2&t=75"), Some(75.0));
        assert_eq!(hint_of(&v[2].player_url), Some(2));
        assert_eq!(hint_of("https://a.example/#n0te-video=x"), None);
        // A YouTube page is its one video; nonsense and other schemes give none.
        assert_eq!(parse_page_videos("garbage", "https://m.youtube.com/watch?v=dQw4w9WgXcQ&t=3").len(), 1);
        assert!(parse_page_videos(js, "file:///etc/passwd").is_empty());
        assert!(parse_page_videos("[1]", page).is_empty());
        assert!(PAGE_VIDEOS_JS.starts_with("(function(){") && PAGE_VIDEOS_JS.ends_with("})()"));
        // Wikipedia takes its sources away at run time: the file's page, at Commons.
        let wp = r#"{"v":[{"k":"own","i":0,"src":"https://en.wikipedia.org/wiki/File:AP11_FINAL_APPROACH.ogv","w":250,"h":188,"y":5,"t":"Final approach"},
            {"k":"own","i":1,"src":"https://de.wikipedia.org/wiki/Datei:Mondlandung.webm","w":250,"h":188,"y":9}]}"#;
        let v = parse_page_videos(wp, "https://en.wikipedia.org/wiki/Apollo_11");
        assert_eq!(v.iter().map(|v| v.download_url.as_str()).collect::<Vec<_>>(), ["https://commons.wikimedia.org/wiki/File:AP11_FINAL_APPROACH.ogv", "https://commons.wikimedia.org/wiki/File:Mondlandung.webm"]);
        assert_eq!(media_page("https://en.wikipedia.org/wiki/Apollo_11"), "https://en.wikipedia.org/wiki/Apollo_11");
        assert_eq!(media_page("https://evil.example/wiki/File:x.ogv"), "https://evil.example/wiki/File:x.ogv");
        assert_eq!(media_page("https://en.wikipedia.org/wiki/File:Photo.jpg"), "https://en.wikipedia.org/wiki/File:Photo.jpg");
    }

    #[test]
    fn sound_comes_back_when_the_page_muted_itself_but_not_when_the_person_did() {
        let muted = State { ok: true, muted: true, ..State::default() };
        let mut s = Sound::default();
        assert!(s.check(&muted, 0.0));
        assert!(!s.check(&muted, 500.0), "waits a little");
        assert!(s.check(&muted, 2000.0));
        assert!(s.check(&muted, 4000.0) && s.check(&muted, 6000.0));
        assert!(!s.check(&muted, 9000.0), "gives up after {SOUND_TRIES}");
        s.reset();
        assert!(s.check(&muted, 10_000.0));
        let mut s = Sound::default();
        s.user(true);
        assert!(!s.check(&muted, 0.0));
        s.user(false);
        assert!(!s.check(&State { ok: true, muted: false, ..State::default() }, 0.0));
        assert!(!s.check(&State { ok: false, muted: true, ..State::default() }, 0.0));
        assert!(script(&Cmd::Mute(false)).contains("unMute") && script(&Cmd::Mute(false)).ends_with("('mute',false)"));
    }
}
