//! 1.0: a design's look drawn on the laptop (core `look` and `chrome`, the same as the tablet's
//! Chrome.kt): shapes iced's own boxes can't draw (cut and hand-drawn corners, double, dashed
//! and hand-drawn lines) around menus, dialogs, cards and the toast; the backdrop behind the
//! library and the settings; the design's body face for all running text; the little sounds.
//!
//! Designs whose shapes iced draws itself (round or square corners, solid lines) don't use the
//! frame: everything stays exactly as it was.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse, overlay, renderer};
use iced::widget::canvas::{self, Frame as Canvas, Path, Stroke};
use iced::{Color, Element, Event, Length, Point, Rectangle, Size, Theme, Vector};
use n0te_core::chrome;
use n0te_core::look::{Corner, Line, Shadow};

use crate::theme::{self, alpha, p};

// --- frames --------------------------------------------------------------------------------------

/// Whether the current design needs [`frame`] (its corners or lines are more than iced's boxes).
pub fn framed() -> bool {
    needs_frame(theme::look().shape)
}

fn needs_frame(s: n0te_core::look::Shape) -> bool {
    !matches!(s.corner, Corner::Round | Corner::Square) || matches!(s.line, Line::Double | Line::Dashed | Line::Hand)
}

/// What is framed (its colours and corner radius come from the design).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// A menu's card.
    Menu,
    /// A dialog or a floating card.
    Panel,
    /// A card in a screen (a settings card, a notebook in the library): lighter under the pointer
    /// when `hover`.
    Card,
    /// The toast at the bottom.
    Toast,
    /// A box of rows in a screen (a settings card): like a card, without a tint.
    Group,
}

/// `content` in the design's frame for `role`; `seed` keeps a hand-drawn frame the same every
/// frame (an element's name). Designs iced draws itself: `content` as it is (its own style
/// draws the box; see [`framed`] for when its style must leave the box to this).
pub fn frame<'a, M: 'a>(role: Role, seed: &str, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    if !framed() {
        return content.into();
    }
    Element::new(Frame { content: content.into(), role, seed: chrome::seed_of(seed) })
}

struct Frame<'a, M> {
    content: Element<'a, M>,
    role: Role,
    seed: u32,
}

/// The fill, the line (transparent: none) and the corner radius of a role in the current design.
fn paint(role: Role) -> (Color, Color, f32) {
    let s = theme::s();
    let look = theme::look();
    let glass = 1.0 - look.glass;
    let line = match s.fill {
        theme::Fill::Outline => p().border,
        theme::Fill::Rule => alpha(p().text, 0.4),
        theme::Fill::Tonal => Color::TRANSPARENT,
    };
    let line = if look.shape.border <= 0.0 { Color::TRANSPARENT } else { line };
    match role {
        Role::Menu | Role::Toast => (theme::grounded(p().surface), line, s.panel.min(22.0)),
        Role::Panel => (theme::grounded(if s.fill == theme::Fill::Tonal && p().dark { p().surface_2 } else { p().surface }), line, s.panel),
        Role::Card | Role::Group => (alpha(if s.fill == theme::Fill::Rule { p().chrome } else { p().surface }, glass), if s.fill == theme::Fill::Rule && look.shape.border > 0.0 { alpha(p().text, 0.22) } else { line }, s.card.min(20.0)),
    }
}

/// The outline as an iced path.
fn polygon(pts: &[[f32; 2]]) -> Path {
    Path::new(|b| {
        if let Some(first) = pts.first() {
            b.move_to(Point::new(first[0], first[1]));
            for q in &pts[1..] {
                b.line_to(Point::new(q[0], q[1]));
            }
            b.close();
        }
    })
}

/// Draws the frame of `role` on a `size` box: shadow, fill, `hover` tint, the line.
pub fn draw_frame(frame: &mut Canvas, size: Size, role: Role, seed: u32, hover: bool) {
    let look = theme::look();
    let shape = look.shape;
    let (fill, line, radius) = paint(role);
    let w = if line.a > 0.0 { shape.border.max(1.0) } else { 0.0 };
    let hand = shape.line == Line::Hand;
    let outline = |inset: f32| polygon(&chrome::outline(size.width, size.height, inset, radius, shape.corner, hand, seed));
    let body = outline(w / 2.0);
    match shape.shadow {
        Shadow::Hard { dx, dy, color } => {
            frame.translate(Vector::new(dx, dy));
            frame.fill(&body, theme::rgb_of(color));
            frame.translate(Vector::new(-dx, -dy));
        }
        // (Behind something see-through it would show as a grey rim inside.)
        Shadow::Soft if fill.a > 0.99 => {
            for (dy, a) in [(2.0, 0.10), (5.0, 0.06), (9.0, 0.03)] {
                frame.translate(Vector::new(0.0, dy));
                frame.fill(&body, alpha(Color::BLACK, if p().dark { a * 2.5 } else { a }));
                frame.translate(Vector::new(0.0, -dy));
            }
        }
        Shadow::Soft | Shadow::None => {}
    }
    frame.fill(&body, fill);
    if hover {
        frame.fill(&body, alpha(p().text, if p().dark { 0.06 } else { 0.04 }));
    }
    if w > 0.0 {
        match shape.line {
            Line::Solid | Line::Hand => frame.stroke(&body, Stroke::default().with_color(line).with_width(w)),
            Line::Dashed => {
                let (d, g) = chrome::dash(w);
                let dashes = [d, g];
                frame.stroke(&body, Stroke { line_dash: canvas::LineDash { segments: &dashes, offset: 0 }, ..Stroke::default().with_color(line).with_width(w) });
            }
            Line::Double => {
                let dw = chrome::double_width(shape.border);
                frame.stroke(&outline(dw / 2.0), Stroke::default().with_color(line).with_width(dw));
                frame.stroke(&outline(dw * 1.5 + chrome::double_gap(dw)), Stroke::default().with_color(line).with_width(dw));
            }
        }
    }
}

impl<M> Widget<M, Theme, iced::Renderer> for Frame<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>, viewport: &Rectangle) {
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
        // The card's tint follows the pointer.
        if self.role == Role::Card && matches!(event, Event::Mouse(mouse::Event::CursorMoved { .. })) {
            shell.request_redraw();
        }
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        use iced::advanced::Renderer as _;
        use iced::advanced::graphics::geometry::Renderer as _;
        let b = layout.bounds();
        if b.width >= 1.0 && b.height >= 1.0 {
            let mut c = Canvas::new(renderer, b.size());
            draw_frame(&mut c, b.size(), self.role, self.seed, self.role == Role::Card && cursor.is_over(b));
            let g = c.into_geometry();
            renderer.with_translation(Vector::new(b.x, b.y), |r| r.draw_geometry(g));
        }
        // A layer of their own: the frame is a mesh, and a mesh lies over the flat boxes
        // (switches, fields, buttons) drawn in the same layer.
        renderer.with_layer(*viewport, |r| self.content.as_widget().draw(&tree.children[0], r, theme, style, layout, cursor, viewport));
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, M, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

// --- the backdrop ----------------------------------------------------------------------------------

/// The current design's backdrop behind the library or the settings (none: the plain background).
pub fn backdrop<'a, M: 'a>() -> Option<Element<'a, M>> {
    let look = theme::look();
    let b = look.backdrop.clone()?;
    let picture = if b.kind == n0te_core::look::BackdropKind::Picture { picture(&p().id) } else { None };
    let layer = Backdrop { b, picture: picture.is_some() };
    let canvas: Element<'a, M> = iced::widget::canvas(layer).width(Length::Fill).height(Length::Fill).into();
    Some(match picture {
        Some(h) => iced::widget::stack![canvas, iced::widget::image(h).width(Length::Fill).height(Length::Fill).content_fit(iced::ContentFit::Cover)].into(),
        None => canvas,
    })
}

/// `screen` over the design's backdrop (as it is where the design has none).
pub fn grounded<'a, M: 'a>(screen: impl Into<Element<'a, M>>) -> Element<'a, M> {
    match backdrop() {
        Some(b) => {
            let base = iced::widget::container(b).width(Length::Fill).height(Length::Fill).style(theme::chrome);
            iced::widget::stack![base, screen.into()].width(Length::Fill).height(Length::Fill).into()
        }
        None => screen.into(),
    }
}

/// Where a design's own picture lies on this device (Glas: "Eigenes Bild").
pub fn picture_path(design: &str) -> std::path::PathBuf {
    theme::designs_dir().join(format!("{design}.backdrop.jpg"))
}

/// Keeps a copy of `from` as the picture behind `design` (decoded to know it is one).
pub fn set_picture(design: &str, from: &std::path::Path) -> Result<(), String> {
    if crate::images::thumbnail(from, 16).is_none() {
        return Err(crate::i18n::tr("Das Bild ließ sich nicht lesen").to_string());
    }
    let to = picture_path(design);
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::copy(from, &to).map(|_| ()).map_err(|e| e.to_string())
}

fn picture(design: &str) -> Option<iced::widget::image::Handle> {
    let path = picture_path(design);
    path.is_file().then(|| iced::widget::image::Handle::from_path(path))
}

struct Backdrop {
    b: n0te_core::look::Backdrop,
    /// A picture lies over it (only the gradient's colours show at its edges).
    picture: bool,
}

#[derive(Default)]
struct BackdropState {
    cache: canvas::Cache,
    size: Size,
    design: String,
}

impl<M> canvas::Program<M> for Backdrop {
    type State = std::cell::RefCell<BackdropState>;

    fn draw(&self, state: &Self::State, renderer: &iced::Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut st = state.borrow_mut();
        let id = format!("{}:{}", p().id, theme::plain());
        if st.size != bounds.size() || st.design != id {
            st.cache.clear();
            st.size = bounds.size();
            st.design = id;
        }
        if self.picture {
            return Vec::new();
        }
        let c = p();
        let rgb = |c: Color| -> u32 { ((c.r * 255.0) as u32) << 16 | ((c.g * 255.0) as u32) << 8 | (c.b * 255.0) as u32 };
        let prims = chrome::backdrop(&self.b, rgb(c.chrome), rgb(c.accent), rgb(c.text), bounds.width, bounds.height);
        vec![st.cache.draw(renderer, bounds.size(), |f| {
            for pr in &prims {
                draw_prim(f, pr, bounds.size());
            }
        })]
    }
}

fn draw_prim(f: &mut Canvas, pr: &chrome::Prim, size: Size) {
    use iced::widget::canvas::gradient::Linear;
    let col = |c: u32, a: f32| alpha(theme::rgb_of(c), a);
    match pr {
        chrome::Prim::Gradient { colors } => {
            let n = colors.len().max(2) - 1;
            let mut g = Linear::new(Point::ORIGIN, Point::new(0.0, size.height));
            for (i, c) in colors.iter().enumerate().take(8) {
                g = g.add_stop(i as f32 / n as f32, theme::rgb_of(*c));
            }
            f.fill_rectangle(Point::ORIGIN, size, g);
        }
        chrome::Prim::Line { x0, y0, x1, y1, width, color, alpha: a } => {
            f.stroke(&Path::line(Point::new(*x0, *y0), Point::new(*x1, *y1)), Stroke::default().with_color(col(*color, *a)).with_width(*width));
        }
        chrome::Prim::Dot { x, y, r, color, alpha: a } => f.fill(&Path::circle(Point::new(*x, *y), *r), col(*color, *a)),
        chrome::Prim::Blot { x, y, r, color, alpha: a } => {
            // A soft blot: rings fading outwards (iced has no radial gradient).
            let steps = 14;
            for i in (1..=steps).rev() {
                let t = i as f32 / steps as f32;
                f.fill(&Path::circle(Point::new(*x, *y), r * t), col(*color, a / steps as f32 * 1.6 * (1.0 - t * 0.5)));
            }
        }
    }
}

// --- words and time -------------------------------------------------------------------------------

/// The library's title in the design: its word for "library" ("LEVEL 26": {n} = the notebooks)
/// or, in a design that greets, "Guten Morgen" by the time of day.
pub fn library_title(notebooks: usize) -> String {
    theme::look().title(crate::i18n::lang() == crate::i18n::Lang::En, notebooks, (now().minute / 60) as u32)
}

/// What the toast says when something was kept: the design's own word ("Klebt!", "+100
/// GEMERKT") where it has one, else n0te's `plain`.
pub fn saved_said(plain: &str) -> String {
    let en = crate::i18n::lang() == crate::i18n::Lang::En;
    let own = theme::look().words.de.contains_key("saved") || (en && theme::look().words.en.contains_key("saved"));
    if own { theme::word("saved") } else { plain.to_string() }
}

/// Now, as the device's clock says it: minutes after local midnight, the day of the year and the
/// time zone (minutes east of UTC).
pub fn now() -> n0te_core::design_pick::Now {
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let local = n0te_platform::local_time(unix);
    // "YYYY-MM-DD HH:MM" (" UTC" when the zone can't be read).
    let parse = || -> Option<(i64, i64, i64, i64, i64)> {
        let (d, t) = local.split_once(' ')?;
        let mut dp = d.split('-').map(|x| x.parse::<i64>().ok());
        let (y, m, dd) = (dp.next()??, dp.next()??, dp.next()??);
        let (h, mi) = t.split_once(':')?;
        Some((y, m, dd, h.parse().ok()?, mi.get(..2)?.parse().ok()?))
    };
    let Some((y, m, d, h, mi)) = parse() else { return n0te_core::design_pick::Now { minute: 720, day_of_year: 172, utc_offset: 0 } };
    // Days from civil (H. Hinnant), for the offset and the day of the year.
    let days = |y: i64, m: i64, d: i64| {
        let yy = if m <= 2 { y - 1 } else { y };
        let era = yy.div_euclid(400);
        let yoe = yy - era * 400;
        let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    };
    let local_min = days(y, m, d) * 1440 + h * 60 + mi;
    let utc_offset = if local.ends_with("UTC") { 0 } else { (local_min - (unix as i64) / 60) as i32 };
    let day_of_year = (days(y, m, d) - days(y, 1, 1) + 1) as u16;
    n0te_core::design_pick::Now { minute: (h * 60 + mi).clamp(0, 1439) as u16, day_of_year, utc_offset: (utc_offset as f32 / 15.0).round() as i32 * 15 }
}

// --- which design shows ------------------------------------------------------------------------------

/// "Eigenes Design je Ordner" and "Tag und Nacht": shows the design for the folder on screen and
/// the time of day. Cheap when nothing it depends on changed.
pub fn follow(app: &mut crate::app::App) {
    use n0te_core::design_pick as pick;
    if app.workshop.is_some() {
        return;
    }
    let st = &app.settings;
    let folder = if !st.folder_designs {
        None
    } else {
        match &app.screen {
            crate::app::Screen::Notebook(s) => s.panes.first().map(|o| o.nb.folder()),
            crate::app::Screen::Library => match &app.shelf.pick {
                crate::shelf::Pick::Folder(f) => Some(f.clone()),
                _ => None,
            },
        }
    };
    let now = if st.day_night { now() } else { pick::Now { minute: 0, day_of_year: 1, utc_offset: 0 } };
    let following = st.folder_designs || st.day_night;
    let key = if following {
        format!("{}\n{}\n{}\n{}\n{}\n{}\n{:?}\n{}", st.theme, st.folder_designs, st.folder_rules, st.day_night, st.night_design, st.night_when, folder, now.minute)
    } else {
        String::new()
    };
    if key == app.design_key {
        return;
    }
    let was_following = !app.design_key.is_empty();
    app.design_key = key;
    let (id, why) = if following {
        let plan = pick::Plan {
            chosen: st.theme.clone(),
            folders: st.folder_designs.then(|| pick::parse_folders(&st.folder_rules)),
            day_night: st.day_night.then(|| pick::DayNight { day: st.theme.clone(), night: st.night_design.clone(), schedule: pick::Schedule::from_text(&st.night_when) }),
        };
        pick::pick(&plan, folder.as_deref(), now, &n0te_core::design::load_dir(&app.designs_dir))
    } else if was_following {
        (st.theme.clone(), None)
    } else {
        return;
    };
    if let Some(why) = why {
        let text = why.text(crate::i18n::lang() == crate::i18n::Lang::En).to_string();
        if app.status.as_deref() != Some(text.as_str()) {
            app.say(text);
        }
    }
    if theme::p().id != id {
        theme::set_theme(&id);
        app.reopen();
    }
}

// --- the body face ----------------------------------------------------------------------------------

/// Makes the design's body face the one all running text without a face of its own is set in
/// (the app's default font is the generic sans serif; see lib.rs).
pub fn apply_body_face() {
    use iced::advanced::graphics::text::font_system;
    let family = theme::look().fonts.body.family();
    if let Ok(mut fs) = font_system().write() {
        let db = fs.raw().db_mut();
        db.set_sans_serif_family(family);
        // Text laid out before knows to lay itself out again (the version goes up).
        fs.load_font(std::borrow::Cow::Owned(Vec::new()));
    }
}

// --- sounds -------------------------------------------------------------------------------------------

/// "Töne" (Einstellungen › Design): off unless the person turns them on.
static SOUNDS_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_sounds(on: bool) {
    SOUNDS_ON.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Plays the design's sound for `cue` when sounds are on (nothing in tests).
pub fn sound(cue: n0te_core::sounds::Cue) {
    if !SOUNDS_ON.load(std::sync::atomic::Ordering::Relaxed) || cfg!(test) {
        return;
    }
    let kind = theme::look().sounds;
    if kind == n0te_core::look::Sounds::None {
        return;
    }
    play(kind, cue);
}

/// Plays a sound whatever the switch says (the Werkstatt's "Anhören").
pub fn play(kind: n0te_core::look::Sounds, cue: n0te_core::sounds::Cue) {
    let wav = n0te_core::sounds::wav(&n0te_core::sounds::pcm(kind, cue));
    if wav.len() <= 44 {
        return;
    }
    platform_play(kind, cue, wav);
}

#[cfg(target_os = "linux")]
fn platform_play(kind: n0te_core::look::Sounds, cue: n0te_core::sounds::Cue, wav: Vec<u8>) {
    // A small file per sound in the cache, played by the system's player (PipeWire, Pulse, ALSA).
    let dir = n0te_platform::paths::cache_dir().join("sounds");
    let path = dir.join(format!("{}-{}.wav", kind.id(), cue.id()));
    if !path.is_file() && (std::fs::create_dir_all(&dir).is_err() || std::fs::write(&path, &wav).is_err()) {
        return;
    }
    std::thread::spawn(move || {
        for player in ["pw-play", "paplay", "aplay"] {
            let mut c = std::process::Command::new(player);
            if player == "aplay" {
                c.arg("-q");
            }
            match c.arg(&path).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status() {
                Ok(s) if s.success() => return,
                _ => continue,
            }
        }
    });
}

#[cfg(windows)]
fn platform_play(kind: n0te_core::look::Sounds, cue: n0te_core::sounds::Cue, wav: Vec<u8>) {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    // PlaySound plays from memory that must stay while it sounds: each sound is kept for good.
    static KEPT: LazyLock<Mutex<HashMap<(u8, u8), &'static [u8]>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
    let key = (kind as u8, cue as u8);
    let bytes: &'static [u8] = {
        let mut k = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        *k.entry(key).or_insert_with(|| Box::leak(wav.into_boxed_slice()))
    };
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    // SAFETY: `bytes` is a whole WAV file that lives as long as the program.
    unsafe {
        PlaySoundW(bytes.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn platform_play(_kind: n0te_core::look::Sounds, _cue: n0te_core::sounds::Cue, _wav: Vec<u8>) {
    // The iPad: not yet (see the report).
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_shapes_iced_cant_draw_are_framed() {
        let shape = |id: &str| n0te_core::design::find(id, &[]).look.shape;
        for d in &n0te_core::design::builtins()[..n0te_core::design::CLASSICS] {
            assert!(!needs_frame(d.look.shape), "{}: the classics draw as before", d.id);
        }
        assert!(needs_frame(shape("skizzenbuch")), "hand-drawn corners and lines");
        assert!(needs_frame(shape("morgenzeitung")), "a double frame");
        assert!(needs_frame(shape("aquarell")), "uneven corners");
        assert!(!needs_frame(shape("arcade")), "square, thick and hard-shadowed: iced draws that itself");
    }

}

// --- the library's title --------------------------------------------------------------------------

/// The library's title with the design's flourish, as drawn: a second print in the accent under
/// a hard-shadowed design, a pen's wavy line under hand-drawn ones, a newspaper's rules.
pub fn title<'a, M: 'a>(label: &str, size: f32) -> Element<'a, M> {
    use iced::widget::{container, stack, text::Wrapping};
    let look = theme::look();
    let words = theme::heading(label, size).wrapping(Wrapping::None);
    if matches!(look.shape.shadow, Shadow::Hard { .. }) {
        let under = container(theme::heading(label, size).color(p().accent).wrapping(Wrapping::None)).padding(iced::Padding { left: 3.0, top: 3.0, ..iced::Padding::ZERO });
        return stack![under, words].into();
    }
    // The words give the size; the pen's line or the rules are drawn around them.
    let deco = |pad: iced::Padding| -> Element<'a, M> {
        let lines = iced::widget::canvas(TitleLines { hand: look.shape.line == Line::Hand }).width(Length::Fill).height(Length::Fill);
        stack![container(theme::heading(label, size).wrapping(Wrapping::None)).padding(pad), lines].into()
    };
    match look.shape.line {
        Line::Hand => deco(iced::Padding { bottom: 8.0, ..iced::Padding::ZERO }),
        Line::Double => deco(iced::Padding { top: 7.0, bottom: 4.0, ..iced::Padding::ZERO }),
        _ => words.into(),
    }
}

struct TitleLines {
    hand: bool,
}

impl<M> canvas::Program<M> for TitleLines {
    type State = ();
    fn draw(&self, _: &(), renderer: &iced::Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = Canvas::new(renderer, bounds.size());
        if self.hand {
            let path = Path::new(|b| {
                let y = bounds.height - 4.0;
                b.move_to(Point::new(0.0, y));
                let (mut x, mut up) = (0.0, true);
                while x + 6.0 <= bounds.width {
                    b.quadratic_curve_to(Point::new(x + 3.0, y + if up { -3.0 } else { 3.0 }), Point::new(x + 6.0, y));
                    x += 6.0;
                    up = !up;
                }
            });
            f.stroke(&path, Stroke::default().with_color(p().accent).with_width(1.6));
        } else {
            for y in [0.5, 3.5, bounds.height - 0.5] {
                f.fill_rectangle(Point::new(0.0, y - 0.5), Size::new(bounds.width, 1.0), p().text);
            }
        }
        vec![f.into_geometry()]
    }
}
