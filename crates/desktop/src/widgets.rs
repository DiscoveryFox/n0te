//! Small custom widgets: a drag grip (move / resize text boxes), Escape on a text field, room
//! left below a part of a column (a dialog's buttons under a scrolling body), the pointer on a
//! library card (right click, drag, drop), the layer that closes a menu, and the split's parts:
//! a pane that notices it is used, the divider between two panes.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{self, Renderer as _};
use iced::advanced::widget::{self, Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse, overlay};
use iced::keyboard::{self, Key, key::Named};
use iced::{Border, Color, Element, Event, Length, Point, Rectangle, Size, Theme, Vector};

use crate::theme;

// --- pictures that change all the time ----------------------------------------------------------

/// Puts picture `handle` on the graphics card before it is drawn. iced uploads pictures over
/// 2 MB in the background and draws nothing until they are there: a web page, whose every change
/// is a new picture, blinked white at each key and scroll.
pub fn ready(renderer: &iced::Renderer, handle: &iced::widget::image::Handle) {
    // (Failing, it is drawn as any other picture: when the background upload is done.)
    let _ = iced::advanced::image::Renderer::load_image(renderer, handle);
}

/// A picture replaced by a new one again and again (a shared page, a video, the webcam): drawn
/// [`ready`], without a gap between two of them.
pub struct Live {
    handle: iced::widget::image::Handle,
    image: iced::widget::image::Image,
}

/// `handle` as `look` sets it up (its size and fit), drawn as [`Live`].
pub fn live(handle: &iced::widget::image::Handle, look: impl FnOnce(iced::widget::image::Image) -> iced::widget::image::Image) -> Live {
    Live { handle: handle.clone(), image: look(iced::widget::image(handle.clone())) }
}

impl<Message> Widget<Message, Theme, iced::Renderer> for Live {
    fn size(&self) -> Size<Length> {
        Widget::<Message, Theme, iced::Renderer>::size(&self.image)
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        Widget::<Message, Theme, iced::Renderer>::layout(&mut self.image, tree, renderer, limits)
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        ready(renderer, &self.handle);
        Widget::<Message, Theme, iced::Renderer>::draw(&self.image, tree, renderer, theme, style, layout, cursor, viewport);
    }
}

impl<'a, Message: 'a> From<Live> for Element<'a, Message> {
    fn from(live: Live) -> Element<'a, Message> {
        Element::new(live)
    }
}

// --- fingers ---------------------------------------------------------------------------------
//
// iced brings fingers as touch events only (the iPad; touch screens on Windows too), while the
// widgets here were made for the mouse. A finger counts as the left button ([`as_mouse`]), and
// one held still for [`HOLD`] as the right one: Android's long press ([`Finger`]).

/// How long a finger rests on a control before it is a hold (a right click), as on Android.
pub const HOLD: std::time::Duration = std::time::Duration::from_millis(500);
/// How far a finger may wander and still tap or hold (px).
const TOUCH_SLOP: f32 = 10.0;

/// The mouse event a touch stands for: a finger down is the left button pressed, its moves are
/// the cursor's, lifting (or losing) it lets go. None for everything else.
pub fn as_mouse(event: &Event) -> Option<Event> {
    use iced::touch::Event as T;
    Some(match event {
        Event::Touch(T::FingerPressed { .. }) => Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Touch(T::FingerMoved { position, .. }) => Event::Mouse(mouse::Event::CursorMoved { position: *position }),
        Event::Touch(T::FingerLifted { .. } | T::FingerLost { .. }) => Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        _ => return None,
    })
}

/// What one finger on a control did ([`Finger::track`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Touch {
    None,
    Down(Point),
    Move(Point),
    /// It lifted at that point; `held`: after a hold; `tap`: it neither wandered nor was held.
    Up { at: Point, held: bool, tap: bool },
    /// The system took it (or a second finger came): neither tap nor hold.
    Lost,
    /// It rested [`HOLD`] without wandering: a long press there.
    Hold(Point),
}

/// One finger on a control: where it went down, whether it wandered, whether it was held.
#[derive(Debug, Default, Clone, Copy)]
pub struct Finger {
    id: Option<u64>,
    start: Point,
    at: Point,
    since: Option<std::time::Instant>,
    moved: bool,
    held: bool,
}

impl Finger {
    /// Whether a finger is down on the control.
    pub fn down(&self) -> bool {
        self.id.is_some()
    }

    /// After a hold, until the finger lifts.
    pub fn held(&self) -> bool {
        self.held
    }

    /// Follows the first finger that goes down in `bounds`; with `hold`, one that rests there
    /// [`HOLD`] reports [`Touch::Hold`] (a redraw is asked for then, which brings the check).
    pub fn track<M>(&mut self, event: &Event, bounds: Rectangle, hold: bool, shell: &mut Shell<'_, M>) -> Touch {
        use iced::touch::Event as T;
        match event {
            Event::Touch(T::FingerPressed { id, position }) => {
                if self.id.is_some() {
                    // A second finger (a pinch): no tap and no hold for the first.
                    self.moved = true;
                    return Touch::None;
                }
                if !bounds.contains(*position) {
                    return Touch::None;
                }
                let now = std::time::Instant::now();
                *self = Finger { id: Some(id.0), start: *position, at: *position, since: Some(now), moved: false, held: false };
                if hold {
                    shell.request_redraw_at(now + HOLD);
                }
                Touch::Down(*position)
            }
            Event::Touch(T::FingerMoved { id, position }) if self.id == Some(id.0) => {
                self.at = *position;
                if self.start.distance(*position) > TOUCH_SLOP {
                    self.moved = true;
                }
                Touch::Move(*position)
            }
            Event::Touch(T::FingerLifted { id, position }) if self.id == Some(id.0) => {
                let (held, tap) = (self.held, !self.held && !self.moved);
                *self = Finger::default();
                Touch::Up { at: *position, held, tap }
            }
            Event::Touch(T::FingerLost { id, .. }) if self.id == Some(id.0) => {
                *self = Finger::default();
                Touch::Lost
            }
            Event::Window(iced::window::Event::RedrawRequested(now)) if hold && self.id.is_some() && !self.moved && !self.held => {
                let Some(due) = self.since.map(|s| s + HOLD) else { return Touch::None };
                if *now >= due {
                    self.held = true;
                    Touch::Hold(self.at)
                } else {
                    // An earlier frame: the check is asked for again.
                    shell.request_redraw_at(due);
                    Touch::None
                }
            }
            _ => Touch::None,
        }
    }
}

/// The event the content under a control gets: after a hold the lift is no tap (it is told the
/// finger was lost, so a button under it lets go without clicking).
fn for_content(event: &Event, held: bool) -> std::borrow::Cow<'_, Event> {
    use iced::touch::Event as T;
    match event {
        Event::Touch(T::FingerLifted { id, position }) if held => std::borrow::Cow::Owned(Event::Touch(T::FingerLost { id: *id, position: *position })),
        _ => std::borrow::Cow::Borrowed(event),
    }
}

/// A small handle that reports drag movement (screen pixels) and the end of the drag.
pub struct Grip<'a, Message> {
    label: &'static str,
    on_drag: Box<dyn Fn(Vector) -> Message + 'a>,
    on_end: Message,
    interaction: mouse::Interaction,
}

pub fn grip<'a, Message>(label: &'static str, interaction: mouse::Interaction, on_drag: impl Fn(Vector) -> Message + 'a, on_end: Message) -> Grip<'a, Message> {
    Grip { label, on_drag: Box::new(on_drag), on_end, interaction }
}

#[derive(Default)]
struct State {
    last: Option<Point>,
}

const SIZE: f32 = 24.0;

impl<'a, Message: Clone> Widget<Message, Theme, iced::Renderer> for Grip<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(SIZE), Length::Fixed(SIZE))
    }
    fn layout(&mut self, _tree: &mut widget::Tree, _renderer: &iced::Renderer, _limits: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(SIZE, SIZE))
    }

    fn update(&mut self, tree: &mut widget::Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, _renderer: &iced::Renderer, _clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, _viewport: &Rectangle) {
        let state = tree.state.downcast_mut::<State>();
        // A finger drags it like the mouse (n0te Tablet on touch screens, the iPad).
        let finger = as_mouse(event);
        let event = finger.as_ref().unwrap_or(event);
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position_over(layout.bounds()) {
                    state.last = Some(p);
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some(last) = state.last {
                    state.last = Some(*position);
                    shell.publish((self.on_drag)(*position - last));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.last.take().is_some() {
                    shell.publish(self.on_end.clone());
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(&self, tree: &widget::Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &iced::Renderer) -> mouse::Interaction {
        if tree.state.downcast_ref::<State>().last.is_some() || cursor.is_over(layout.bounds()) { self.interaction } else { mouse::Interaction::None }
    }

    fn draw(&self, _tree: &widget::Tree, renderer: &mut iced::Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let b = layout.bounds();
        let hover = cursor.is_over(b);
        renderer.fill_quad(
            renderer::Quad { bounds: b, border: Border { color: theme::p().accent, width: 1.0, radius: 6.0.into() }, ..Default::default() },
            if hover { theme::p().accent } else { Color::WHITE },
        );
        renderer.fill_text(
            text::Text {
                content: self.label.to_string(),
                bounds: b.size(),
                size: 13.0.into(),
                line_height: text::LineHeight::default(),
                font: theme::SANS_BOLD,
                align_x: text::Alignment::Center,
                align_y: iced::alignment::Vertical::Center,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::None,
            },
            b.center(),
            if hover { Color::WHITE } else { theme::p().accent },
            *viewport,
        );
    }
}

impl<'a, Message: Clone + 'a> From<Grip<'a, Message>> for Element<'a, Message> {
    fn from(g: Grip<'a, Message>) -> Self {
        Element::new(g)
    }
}

/// A text field that also reports Escape: the field itself only lets go of the focus (and keeps
/// the key from the app's shortcuts), this sends `on_escape` too — while it had the focus.
pub struct OnEscape<'a, Message> {
    content: Element<'a, Message>,
    on_escape: Message,
}

pub fn on_escape<'a, Message>(content: impl Into<Element<'a, Message>>, on_escape: Message) -> OnEscape<'a, Message> {
    OnEscape { content: content.into(), on_escape }
}

impl<'a, Message: Clone> Widget<Message, Theme, iced::Renderer> for OnEscape<'a, Message> {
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
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        let escape = matches!(event, Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(Named::Escape), .. })) && !shell.is_event_captured();
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
        // A text field takes Escape only while it has the focus.
        if escape && shell.is_event_captured() {
            shell.publish(self.on_escape.clone());
        }
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a, Message: Clone + 'a> From<OnEscape<'a, Message>> for Element<'a, Message> {
    fn from(w: OnEscape<'a, Message>) -> Self {
        Element::new(w)
    }
}

/// `content` laid out with `below` pixels less height than it is offered: in a column, the
/// rows after it keep that much room (a scrolling dialog body over the dialog's buttons — a
/// column gives its rows the height in order, so a tall body would push them out).
pub struct LeaveRoom<'a, Message> {
    content: Element<'a, Message>,
    below: f32,
    right: f32,
}

pub fn leave_room<'a, Message>(content: impl Into<Element<'a, Message>>, below: f32) -> LeaveRoom<'a, Message> {
    LeaveRoom { content: content.into(), below, right: 0.0 }
}

/// `content` laid out with `right` pixels less width than it is offered: in a row, what comes
/// after it keeps that much room (a long folder name beside its "+ Ordner" button: the name is
/// cut, the button keeps its size).
pub fn leave_room_right<'a, Message>(content: impl Into<Element<'a, Message>>, right: f32) -> LeaveRoom<'a, Message> {
    LeaveRoom { content: content.into(), below: 0.0, right }
}

impl<'a, Message> Widget<Message, Theme, iced::Renderer> for LeaveRoom<'a, Message> {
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
        let max = limits.max();
        let limits = if max.height.is_finite() { limits.max_height((max.height - self.below).max(0.0)) } else { *limits };
        let limits = if max.width.is_finite() { limits.max_width((max.width - self.right).max(0.0)) } else { limits };
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, &limits)
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<LeaveRoom<'a, Message>> for Element<'a, Message> {
    fn from(w: LeaveRoom<'a, Message>) -> Self {
        Element::new(w)
    }
}

/// A line of text that ends in "…" where its room does, before `tail` ("Mathematische Met…,
/// Seite 12"): iced has no ellipsis, and cutting by letters fits no face and no width.
pub struct Shorten<'a, Message> {
    title: String,
    tail: String,
    line: Box<dyn Fn(String) -> Element<'a, Message> + 'a>,
    shown: Element<'a, Message>,
}

/// `title` and `tail` in one line made by `line`, the title shortened to the room there is.
pub fn shorten<'a, Message>(title: &str, tail: &str, line: impl Fn(String) -> Element<'a, Message> + 'a) -> Shorten<'a, Message> {
    let shown = line(format!("{title}{tail}"));
    Shorten { title: title.to_string(), tail: tail.to_string(), line: Box::new(line), shown }
}

impl<Message> Widget<Message, Theme, iced::Renderer> for Shorten<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.shown)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.shown));
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let room = limits.max().width;
        let loose = layout::Limits::new(Size::ZERO, Size::new(f32::INFINITY, limits.max().height));
        let chars: Vec<char> = self.title.chars().collect();
        // (The whole line first; then how many letters of the title fit, halving.)
        self.shown = (self.line)(format!("{}{}", self.title, self.tail));
        let mut node = self.shown.as_widget_mut().layout(&mut tree.children[0], renderer, &loose);
        if node.size().width <= room {
            return node;
        }
        let (mut low, mut high) = (0, chars.len());
        while low < high {
            let n = (low + high).div_ceil(2);
            let mut e = (self.line)(self.cut(&chars, n));
            if e.as_widget_mut().layout(&mut tree.children[0], renderer, &loose).size().width <= room { low = n } else { high = n - 1 }
        }
        self.shown = (self.line)(self.cut(&chars, low));
        node = self.shown.as_widget_mut().layout(&mut tree.children[0], renderer, &loose);
        node
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        self.shown.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.shown.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }
}

impl<Message> Shorten<'_, Message> {
    fn cut(&self, chars: &[char], n: usize) -> String {
        format!("{}…{}", chars[..n].iter().collect::<String>().trim_end(), self.tail)
    }
}

impl<'a, Message: 'a> From<Shorten<'a, Message>> for Element<'a, Message> {
    fn from(w: Shorten<'a, Message>) -> Self {
        Element::new(w)
    }
}

/// What dragging a library card reports: it started (past a few pixels), the pointer moved,
/// it ended (positions in the window).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Drag {
    Start(Point),
    Move(Point),
    End,
}

/// How far the pointer moves with the button held before a press becomes a drag.
const DRAG_START: f32 = 6.0;

/// A card or a row in the library. A right click (and, with `on_left`, a left one) reports
/// where it happened in the window; with `on_drag`, holding the button and moving reports a
/// drag; as a drop target (`drop`, while something is dragged) it says when the pointer comes
/// over it and when it leaves. Plain clicks go on to the content (a button).
pub struct Pointer<'a, Message> {
    content: Element<'a, Message>,
    on_right: Option<Box<dyn Fn(Point) -> Message + 'a>>,
    on_left: Option<Box<dyn Fn(Point) -> Message + 'a>>,
    on_drag: Option<Box<dyn Fn(Drag) -> Message + 'a>>,
    drop: Option<(Message, Message)>,
    hold_by_touch: bool,
}

pub fn pointer<'a, Message>(content: impl Into<Element<'a, Message>>) -> Pointer<'a, Message> {
    Pointer { content: content.into(), on_right: None, on_left: None, on_drag: None, drop: None, hold_by_touch: true }
}

impl<'a, Message> Pointer<'a, Message> {
    pub fn on_right(mut self, f: impl Fn(Point) -> Message + 'a) -> Self {
        self.on_right = Some(Box::new(f));
        self
    }
    pub fn on_left(mut self, f: impl Fn(Point) -> Message + 'a) -> Self {
        self.on_left = Some(Box::new(f));
        self
    }
    pub fn on_drag(mut self, f: impl Fn(Drag) -> Message + 'a) -> Self {
        self.on_drag = Some(Box::new(f));
        self
    }
    /// A drop target while `active`: `over` when the pointer comes over it, `left` when it goes.
    pub fn drop_target(mut self, active: bool, over: Message, left: Message) -> Self {
        self.drop = active.then_some((over, left));
        self
    }
    /// Whether a finger held still is its right click (default; off where a resting finger
    /// means something else, e.g. writing with the finger).
    pub fn hold_by_touch(mut self, on: bool) -> Self {
        self.hold_by_touch = on;
        self
    }
}

#[derive(Default)]
struct PointerState {
    /// The pointer in the window: the events carry it (inside a scrolling list the cursor is
    /// shifted by the scrolling, a menu wants the real spot).
    at: Option<Point>,
    pressed: Option<Point>,
    dragging: bool,
    over: bool,
    /// A finger on it: a tap is the left click, a hold the right one; after a hold, moving it
    /// drags (as on Android, where a card is held before it moves).
    finger: Finger,
}

impl<'a, Message: Clone> Widget<Message, Theme, iced::Renderer> for Pointer<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<PointerState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(PointerState::default())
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
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_mut::<PointerState>();
        let at = |state: &PointerState| state.at.or(cursor.position()).unwrap_or(Point::ORIGIN);
        let right = self.on_right.is_some() && self.hold_by_touch;
        match state.finger.track(event, bounds, right || self.on_drag.is_some(), shell) {
            Touch::Hold(p) => {
                state.at = Some(p);
                if self.on_drag.is_some() {
                    state.pressed = Some(p);
                }
                if right && let Some(on_right) = &self.on_right {
                    shell.publish(on_right(p));
                }
            }
            Touch::Move(p) => {
                state.at = Some(p);
                if state.finger.held()
                    && let (Some(start), Some(on_drag)) = (state.pressed, &self.on_drag)
                {
                    if state.dragging {
                        shell.publish(on_drag(Drag::Move(p)));
                    } else if start.distance(p) > DRAG_START {
                        state.dragging = true;
                        shell.publish(on_drag(Drag::Start(p)));
                    }
                    // The list under it doesn't scroll meanwhile.
                    shell.capture_event();
                    return;
                }
            }
            Touch::Up { at: p, held, tap } => {
                state.pressed = None;
                if std::mem::take(&mut state.dragging) {
                    if let Some(on_drag) = &self.on_drag {
                        shell.publish(on_drag(Drag::End));
                    }
                    self.content.as_widget_mut().update(&mut tree.children[0], &for_content(event, true), layout, cursor, renderer, clipboard, shell, viewport);
                    shell.capture_event();
                    return;
                }
                if tap && let Some(on_left) = &self.on_left {
                    shell.publish(on_left(p));
                    shell.capture_event();
                    return;
                }
                if held {
                    self.content.as_widget_mut().update(&mut tree.children[0], &for_content(event, true), layout, cursor, renderer, clipboard, shell, viewport);
                    shell.capture_event();
                    return;
                }
            }
            Touch::Lost => {
                state.pressed = None;
                if std::mem::take(&mut state.dragging)
                    && let Some(on_drag) = &self.on_drag
                {
                    shell.publish(on_drag(Drag::End));
                }
            }
            Touch::Down(_) | Touch::None => {}
        }
        match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                state.at = Some(*position);
                if let (Some(start), Some(on_drag)) = (state.pressed, &self.on_drag) {
                    if state.dragging {
                        shell.publish(on_drag(Drag::Move(*position)));
                    } else if start.distance(*position) > DRAG_START {
                        state.dragging = true;
                        shell.publish(on_drag(Drag::Start(*position)));
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if cursor.is_over(bounds) => {
                if let Some(on_right) = &self.on_right {
                    shell.publish(on_right(at(state)));
                    shell.capture_event();
                    return;
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if cursor.is_over(bounds) => {
                if let Some(on_left) = &self.on_left {
                    shell.publish(on_left(at(state)));
                    shell.capture_event();
                    return;
                }
                if self.on_drag.is_some() {
                    state.pressed = Some(at(state));
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.pressed = None;
                if std::mem::take(&mut state.dragging) {
                    if let Some(on_drag) = &self.on_drag {
                        shell.publish(on_drag(Drag::End));
                    }
                    // The button under it lets go without a click.
                    self.content.as_widget_mut().update(&mut tree.children[0], event, layout, mouse::Cursor::Unavailable, renderer, clipboard, shell, viewport);
                    shell.capture_event();
                    return;
                }
            }
            _ => {}
        }
        // A drop target follows the pointer while something is dragged.
        match &self.drop {
            Some((over, left)) => {
                let now = cursor.is_over(bounds);
                if now != state.over {
                    state.over = now;
                    shell.publish(if now { over.clone() } else { left.clone() });
                }
            }
            None => state.over = false,
        }
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        if tree.state.downcast_ref::<PointerState>().dragging {
            return mouse::Interaction::Grabbing;
        }
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a, Message: Clone + 'a> From<Pointer<'a, Message>> for Element<'a, Message> {
    fn from(w: Pointer<'a, Message>) -> Self {
        Element::new(w)
    }
}

/// An invisible layer over everything under a menu: a press anywhere closes the menu. A left
/// press stops there (it only closes); a right press goes on, so right-clicking another card
/// opens its menu at once. Scrolling closes the menu too.
pub struct Dismiss<Message> {
    on_dismiss: Message,
}

pub fn dismiss<Message>(on_dismiss: Message) -> Dismiss<Message> {
    Dismiss { on_dismiss }
}

impl<Message: Clone> Widget<Message, Theme, iced::Renderer> for Dismiss<Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }
    fn update(&mut self, _tree: &mut Tree, event: &Event, _layout: Layout<'_>, _cursor: mouse::Cursor, _renderer: &iced::Renderer, _clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, _viewport: &Rectangle) {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(button)) => {
                shell.publish(self.on_dismiss.clone());
                if *button != mouse::Button::Right {
                    shell.capture_event();
                }
            }
            // A finger beside the menu closes it too (and only closes).
            Event::Touch(iced::touch::Event::FingerPressed { .. }) => {
                shell.publish(self.on_dismiss.clone());
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::WheelScrolled { .. }) => shell.publish(self.on_dismiss.clone()),
            _ => {}
        }
    }
    fn draw(&self, _tree: &Tree, _renderer: &mut iced::Renderer, _theme: &Theme, _style: &renderer::Style, _layout: Layout<'_>, _cursor: mouse::Cursor, _viewport: &Rectangle) {}
}

impl<'a, Message: Clone + 'a> From<Dismiss<Message>> for Element<'a, Message> {
    fn from(w: Dismiss<Message>) -> Self {
        Element::new(w)
    }
}

/// A pane of the split: a press or a scroll in it reports `on_touch` before its content gets the
/// event (and lets the content have it too), so the pane used last becomes the active one.
pub struct Touched<'a, Message> {
    content: Element<'a, Message>,
    on_touch: Message,
}

pub fn touched<'a, Message>(content: impl Into<Element<'a, Message>>, on_touch: Message) -> Touched<'a, Message> {
    Touched { content: content.into(), on_touch }
}

impl<'a, Message: Clone> Widget<Message, Theme, iced::Renderer> for Touched<'a, Message> {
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
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        let touch = matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::WheelScrolled { .. }));
        let finger = matches!(event, Event::Touch(iced::touch::Event::FingerPressed { position, .. }) if layout.bounds().contains(*position));
        if finger && !shell.is_event_captured() {
            shell.publish(self.on_touch.clone());
        } else if touch && !shell.is_event_captured() && cursor.is_over(layout.bounds()) {
            shell.publish(self.on_touch.clone());
        }
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a, Message: Clone + 'a> From<Touched<'a, Message>> for Element<'a, Message> {
    fn from(w: Touched<'a, Message>) -> Self {
        Element::new(w)
    }
}

/// The split's divider, laid over the whole room: the strip at the cut (`at`, a share of the
/// room) is dragged, reported as the share under the pointer, and let go there. Elsewhere the
/// pointer goes through to the panes.
pub struct Divider<'a, Message> {
    /// Side by side: the strip stands upright.
    across: bool,
    at: f32,
    on_drag: Box<dyn Fn(f32) -> Message + 'a>,
    on_release: Box<dyn Fn(f32) -> Message + 'a>,
    /// A click or tap that didn't move it (window point): its menu.
    on_tap: Option<Box<dyn Fn(Point) -> Message + 'a>>,
}

pub fn divider<'a, Message>(across: bool, at: f32, on_drag: impl Fn(f32) -> Message + 'a, on_release: impl Fn(f32) -> Message + 'a) -> Divider<'a, Message> {
    Divider { across, at, on_drag: Box::new(on_drag), on_release: Box::new(on_release), on_tap: None }
}

impl<'a, Message> Divider<'a, Message> {
    /// A click or tap on it that doesn't move it reports where (the split's menu at its divider).
    pub fn on_tap(mut self, f: impl Fn(Point) -> Message + 'a) -> Self {
        self.on_tap = Some(Box::new(f));
        self
    }
}

#[derive(Default)]
struct DividerState {
    /// Held: the share it was dragged to last.
    held: Option<f32>,
    /// The finger holding it (touch).
    finger: Option<u64>,
    /// Where it was taken, and whether it moved since (else letting go is a tap).
    from: Option<Point>,
    moved: bool,
}

/// How far a held divider moves before it is dragged rather than tapped (px).
const DIVIDER_SLOP: f32 = 4.0;

/// How far either side of the cut the pointer grabs the divider (px).
const GRAB: f32 = 7.0;

impl<Message> Divider<'_, Message> {
    /// Where the cut is (window px, along the room's long side).
    fn cut(&self, b: Rectangle) -> f32 {
        if self.across { b.x + (b.width * self.at).floor() } else { b.y + (b.height * self.at).floor() }
    }
    fn over(&self, b: Rectangle, p: Point) -> bool {
        let cut = self.cut(b);
        b.contains(p) && (if self.across { p.x } else { p.y } - cut).abs() <= GRAB
    }
    fn share(&self, b: Rectangle, p: Point) -> f32 {
        let s = if self.across { (p.x - b.x) / b.width } else { (p.y - b.y) / b.height };
        s.clamp(0.0, 1.0)
    }
    /// Whether the held divider is dragged now (it moved past `slop` once; without a tap
    /// to report, at once).
    fn dragged(&self, state: &mut DividerState, at: Point, slop: f32) -> bool {
        if !state.moved && (self.on_tap.is_none() || state.from.is_none_or(|f| f.distance(at) > slop)) {
            state.moved = true;
        }
        state.moved
    }
    /// What letting go says: a tap (it didn't move) or where it rests.
    fn let_go(&self, state: &mut DividerState, share: f32) -> Message {
        let from = state.from.take();
        match (&self.on_tap, from) {
            (Some(tap), Some(p)) if !state.moved => tap(p),
            _ => (self.on_release)(share),
        }
    }
}

impl<'a, Message> Widget<Message, Theme, iced::Renderer> for Divider<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<DividerState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(DividerState::default())
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, _renderer: &iced::Renderer, _clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, _viewport: &Rectangle) {
        let b = layout.bounds();
        let state = tree.state.downcast_mut::<DividerState>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position_over(b).filter(|p| self.over(b, *p)) {
                    state.held = Some(self.share(b, p));
                    (state.from, state.moved) = (Some(p), false);
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if state.held.is_some() => {
                if self.dragged(state, *position, DIVIDER_SLOP) {
                    let s = self.share(b, *position);
                    state.held = Some(s);
                    shell.publish((self.on_drag)(s));
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(s) = state.held.take() {
                    shell.publish(self.let_go(state, s));
                    shell.capture_event();
                }
            }
            // A finger drags it too (n0te Tablet on a touch screen), with a wider strip to hit.
            Event::Touch(iced::touch::Event::FingerPressed { id, position }) if state.finger.is_none() => {
                let wide = if self.across { (position.x - (b.x + b.width * self.at)).abs() } else { (position.y - (b.y + b.height * self.at)).abs() };
                if b.contains(*position) && wide <= 16.0 {
                    state.finger = Some(id.0);
                    state.held = Some(self.share(b, *position));
                    (state.from, state.moved) = (Some(*position), false);
                    shell.capture_event();
                }
            }
            Event::Touch(iced::touch::Event::FingerMoved { id, position }) if state.finger == Some(id.0) => {
                if self.dragged(state, *position, TOUCH_SLOP) {
                    let s = self.share(b, *position);
                    state.held = Some(s);
                    shell.publish((self.on_drag)(s));
                }
                shell.capture_event();
            }
            Event::Touch(iced::touch::Event::FingerLifted { id, .. } | iced::touch::Event::FingerLost { id, .. }) if state.finger == Some(id.0) => {
                state.finger = None;
                if let Some(s) = state.held.take() {
                    shell.publish(self.let_go(state, s));
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &iced::Renderer) -> mouse::Interaction {
        let held = tree.state.downcast_ref::<DividerState>().held.is_some();
        if held || cursor.position_over(layout.bounds()).is_some_and(|p| self.over(layout.bounds(), p)) {
            if self.across { mouse::Interaction::ResizingHorizontally } else { mouse::Interaction::ResizingVertically }
        } else {
            mouse::Interaction::None
        }
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle) {
        let b = layout.bounds();
        let cut = self.cut(b);
        let hot = tree.state.downcast_ref::<DividerState>().held.is_some() || cursor.position_over(b).is_some_and(|p| self.over(b, p));
        let gap = crate::split::GAP;
        // The gap between the panes, and a short handle in its middle.
        let (strip, handle) = if self.across {
            (Rectangle::new(Point::new(cut - gap / 2.0, b.y), Size::new(gap, b.height)), Rectangle::new(Point::new(cut - 2.0, b.y + b.height / 2.0 - 24.0), Size::new(4.0, 48.0)))
        } else {
            (Rectangle::new(Point::new(b.x, cut - gap / 2.0), Size::new(b.width, gap)), Rectangle::new(Point::new(b.x + b.width / 2.0 - 24.0, cut - 2.0), Size::new(48.0, 4.0)))
        };
        renderer.fill_quad(renderer::Quad { bounds: strip, ..Default::default() }, theme::p().chrome);
        renderer.fill_quad(
            renderer::Quad { bounds: handle, border: Border { radius: 2.0.into(), ..Default::default() }, ..Default::default() },
            if hot { theme::p().accent } else { theme::p().muted },
        );
    }
}

impl<'a, Message: 'a> From<Divider<'a, Message>> for Element<'a, Message> {
    fn from(w: Divider<'a, Message>) -> Self {
        Element::new(w)
    }
}

/// What an icon button does, in a small label under it while the pointer rests on it.
pub fn tip<'a, Message: 'a>(content: impl Into<Element<'a, Message>>, label: &'a str) -> Element<'a, Message> {
    use iced::widget::{container, text, tooltip};
    tooltip(content, container(text(label).size(12)).padding([3, 8]).style(theme::chip), tooltip::Position::Bottom).gap(4).into()
}

/// A control that says where it is when it is pressed: a click (left button released over it)
/// publishes `on_press(bounds)` with its bounds in the window, so a menu can open right below it
/// (Android's anchors). A right click publishes `on_hold` (the pen's long press, the mouse's
/// right button). The content (a styled button) draws as it likes; it gets every event too.
pub struct Anchored<'a, Message> {
    content: Element<'a, Message>,
    on_press: Box<dyn Fn(Rectangle) -> Message + 'a>,
    on_hold: Option<Box<dyn Fn(Rectangle) -> Message + 'a>>,
}

pub fn anchored<'a, Message>(content: impl Into<Element<'a, Message>>, on_press: impl Fn(Rectangle) -> Message + 'a) -> Anchored<'a, Message> {
    Anchored { content: content.into(), on_press: Box::new(on_press), on_hold: None }
}

impl<'a, Message> Anchored<'a, Message> {
    /// What a right click (a long press) does.
    pub fn on_hold(mut self, f: impl Fn(Rectangle) -> Message + 'a) -> Self {
        self.on_hold = Some(Box::new(f));
        self
    }
}

#[derive(Default)]
struct AnchorState {
    pressed: bool,
    /// A finger on it: a tap opens (`on_press`), a hold is the long press (`on_hold`).
    finger: Finger,
}

impl<'a, Message: Clone> Widget<Message, Theme, iced::Renderer> for Anchored<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<AnchorState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(AnchorState::default())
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
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        let bounds = layout.bounds();
        let over = cursor.is_over(bounds);
        let mut held = false;
        if !shell.is_event_captured() {
            let st = tree.state.downcast_mut::<AnchorState>();
            match st.finger.track(event, bounds, self.on_hold.is_some(), shell) {
                Touch::Hold(_) => {
                    if let Some(f) = &self.on_hold {
                        shell.publish(f(bounds));
                    }
                }
                Touch::Up { at, held: h, .. } => {
                    held = h;
                    if !h && bounds.contains(at) {
                        shell.publish((self.on_press)(bounds));
                    }
                }
                _ => {}
            }
            match event {
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if over => st.pressed = true,
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    if std::mem::take(&mut st.pressed) && over {
                        shell.publish((self.on_press)(bounds));
                    }
                }
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if over => {
                    if let Some(f) = &self.on_hold {
                        shell.publish(f(bounds));
                        shell.capture_event();
                        return;
                    }
                }
                _ => {}
            }
        }
        self.content.as_widget_mut().update(&mut tree.children[0], &for_content(event, held), layout, cursor, renderer, clipboard, shell, viewport);
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        let inner = self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer);
        if inner == mouse::Interaction::None && cursor.is_over(layout.bounds()) { mouse::Interaction::Pointer } else { inner }
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a, Message: Clone + 'a> From<Anchored<'a, Message>> for Element<'a, Message> {
    fn from(w: Anchored<'a, Message>) -> Self {
        Element::new(w)
    }
}

/// Content that a sideways swipe (finger, pen or mouse drag) pages through, as Android's
/// palette switcher: past [`SWIPE`] px more sideways than up or down it sends `on_swipe(-1)`
/// (towards the left: the next) or `on_swipe(1)` once per drag, and the drag goes no further.
/// A drag the content takes itself (it captures the move: a colour dragged out) stays its own;
/// after a swipe the content hears the press end away from it (nothing clicks or stays pressed).
pub struct Swipe<'a, Message> {
    content: Element<'a, Message>,
    on_swipe: Box<dyn Fn(i32) -> Message + 'a>,
}

/// How far a drag goes sideways before it is a swipe (px).
pub const SWIPE: f32 = 36.0;

pub fn swipe<'a, Message>(content: impl Into<Element<'a, Message>>, on_swipe: impl Fn(i32) -> Message + 'a) -> Swipe<'a, Message> {
    Swipe { content: content.into(), on_swipe: Box::new(on_swipe) }
}

#[derive(Default)]
struct SwipeState {
    /// Where the drag started, None when nothing is down (or the swipe was sent).
    from: Option<Point>,
    /// The swipe of this drag was sent: the rest of it is swallowed.
    sent: bool,
}

impl<'a, Message> Widget<Message, Theme, iced::Renderer> for Swipe<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<SwipeState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(SwipeState::default())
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
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(child.size(), vec![child])
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        if let Some(l) = layout.children().next() {
            self.content.as_widget_mut().operate(&mut tree.children[0], l, renderer, operation);
        }
    }
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        use iced::touch::Event as T;
        let bounds = layout.bounds();
        let (down, moved, up) = match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => (cursor.position_over(bounds), None, false),
            Event::Touch(T::FingerPressed { position, .. }) => (bounds.contains(*position).then_some(*position), None, false),
            Event::Mouse(mouse::Event::CursorMoved { position }) | Event::Touch(T::FingerMoved { position, .. }) => (None, Some(*position), false),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) | Event::Touch(T::FingerLifted { .. } | T::FingerLost { .. }) => (None, None, true),
            _ => (None, None, false),
        };
        let st = tree.state.downcast_mut::<SwipeState>();
        if let Some(p) = down {
            *st = SwipeState { from: Some(p), sent: false };
        }
        let Some(l) = layout.children().next() else { return };
        // A move the content takes (a colour being dragged out of it): its drag, not a swipe.
        if let (Some(_), Some(_), false) = (st.from, moved, st.sent) {
            self.content.as_widget_mut().update(&mut tree.children[0], event, l, cursor, renderer, clipboard, shell, viewport);
            let st = tree.state.downcast_mut::<SwipeState>();
            if shell.is_event_captured() {
                st.from = None;
                return;
            }
            if let (Some(from), Some(at)) = (st.from, moved) {
                let (dx, dy) = (at.x - from.x, at.y - from.y);
                if dx.abs() > SWIPE && dx.abs() > 1.5 * dy.abs() {
                    shell.publish((self.on_swipe)(if dx < 0.0 { -1 } else { 1 }));
                    *st = SwipeState { from: None, sent: true };
                    shell.capture_event();
                }
            }
            return;
        }
        if st.sent {
            // The swipe's own drag: no button under it may take it as a click. When it ends the
            // content hears so away from it (a finger lost), else a pressed button or a colour
            // ready to be dragged out would wait on.
            if up {
                st.sent = false;
                let lost = for_content(event, true);
                self.content.as_widget_mut().update(&mut tree.children[0], &lost, l, mouse::Cursor::Unavailable, renderer, clipboard, shell, viewport);
            }
            shell.capture_event();
            return;
        }
        if up {
            st.from = None;
        }
        self.content.as_widget_mut().update(&mut tree.children[0], event, l, cursor, renderer, clipboard, shell, viewport);
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        layout.children().next().map_or(mouse::Interaction::None, |l| self.content.as_widget().mouse_interaction(&tree.children[0], l, cursor, viewport, renderer))
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        if let Some(l) = layout.children().next() {
            self.content.as_widget().draw(&tree.children[0], renderer, theme, style, l, cursor, viewport);
        }
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        let l = layout.children().next()?;
        self.content.as_widget_mut().overlay(&mut tree.children[0], l, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Swipe<'a, Message>> for Element<'a, Message> {
    fn from(w: Swipe<'a, Message>) -> Self {
        Element::new(w)
    }
}

/// A card that opens at a control (`anchor`, window bounds), as Android's dropdowns do: centred
/// under it with a 10 px gap, kept inside the window, and above it when there is no room below.
/// Laid over the whole window; only the card itself takes the pointer.
pub struct Popup<'a, Message> {
    anchor: Rectangle,
    content: Element<'a, Message>,
}

pub fn popup<'a, Message>(anchor: Rectangle, content: impl Into<Element<'a, Message>>) -> Popup<'a, Message> {
    Popup { anchor, content: content.into() }
}

/// Where a card of `size` opens at `anchor` in a window of `room` (Android's Dropdown).
pub fn popup_position(anchor: Rectangle, size: Size, room: Size) -> Point {
    const GAP: f32 = 10.0;
    let x = (anchor.center_x() - size.width / 2.0).clamp(GAP, (room.width - size.width - GAP).max(GAP));
    let below = anchor.y + anchor.height + GAP;
    let y = if below + size.height + GAP > room.height && anchor.y - GAP - size.height >= 0.0 {
        anchor.y - GAP - size.height
    } else {
        below.min((room.height - size.height - GAP).max(0.0))
    };
    Point::new(x, y)
}

impl<'a, Message> Widget<Message, Theme, iced::Renderer> for Popup<'a, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let room = limits.max();
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, &layout::Limits::new(Size::ZERO, room));
        let at = popup_position(self.anchor, child.size(), room);
        layout::Node::with_children(room, vec![child.move_to(at)])
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        if let Some(l) = layout.children().next() {
            self.content.as_widget_mut().operate(&mut tree.children[0], l, renderer, operation);
        }
    }
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        let Some(l) = layout.children().next() else { return };
        self.content.as_widget_mut().update(&mut tree.children[0], event, l, cursor, renderer, clipboard, shell, viewport);
        // The card is solid: a click, a finger or the pen (Windows turns it into touches while a
        // menu is open) on it never reaches what is under it, the layer that closes the menu
        // neither: tapping beside a button or swiping across the card keeps it open.
        let on_card = match event {
            Event::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::WheelScrolled { .. }) => cursor.is_over(l.bounds()),
            Event::Touch(iced::touch::Event::FingerPressed { position, .. } | iced::touch::Event::FingerMoved { position, .. } | iced::touch::Event::FingerLifted { position, .. }) => l.bounds().contains(*position),
            _ => false,
        };
        if on_card {
            shell.capture_event();
        }
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        let Some(l) = layout.children().next() else { return mouse::Interaction::None };
        let inner = self.content.as_widget().mouse_interaction(&tree.children[0], l, cursor, viewport, renderer);
        if inner == mouse::Interaction::None && cursor.is_over(l.bounds()) { mouse::Interaction::Idle } else { inner }
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        if let Some(l) = layout.children().next() {
            self.content.as_widget().draw(&tree.children[0], renderer, theme, style, l, cursor, viewport);
        }
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        let l = layout.children().next()?;
        self.content.as_widget_mut().overlay(&mut tree.children[0], l, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Popup<'a, Message>> for Element<'a, Message> {
    fn from(w: Popup<'a, Message>) -> Self {
        Element::new(w)
    }
}

#[cfg(test)]
mod popup_tests {
    use super::*;

    #[test]
    fn a_card_opens_under_its_control_inside_the_window_and_above_when_there_is_no_room() {
        let room = Size::new(1000.0, 700.0);
        let card = Size::new(260.0, 200.0);
        // Centred under the control, 10 px below it.
        let at = popup_position(Rectangle::new(Point::new(400.0, 20.0), Size::new(38.0, 38.0)), card, room);
        assert_eq!(at, Point::new(289.0, 68.0));
        // At the right edge: kept 10 px inside.
        let at = popup_position(Rectangle::new(Point::new(960.0, 20.0), Size::new(38.0, 38.0)), card, room);
        assert_eq!(at.x, 1000.0 - 260.0 - 10.0);
        // Near the bottom (the page chips): above the control.
        let at = popup_position(Rectangle::new(Point::new(400.0, 640.0), Size::new(80.0, 30.0)), card, room);
        assert_eq!(at.y, 640.0 - 10.0 - 200.0);
    }
}

/// Something that can be dragged out (a colour of the bar, down onto the page): a press on it
/// and a move of more than a few px, more up or down than sideways (sideways is a swipe through
/// the palettes), make a drag; while it lasts every move reports where the pointer is
/// (`on_move`, window px, the move captured), letting go reports where it was let go
/// (`on_drop`). A click without moving stays the content's (it picks the colour).
pub struct DragSource<'a, Message> {
    content: Element<'a, Message>,
    on_move: Box<dyn Fn(Point) -> Message + 'a>,
    on_drop: Box<dyn Fn(Point) -> Message + 'a>,
}

pub fn drag_source<'a, Message>(content: impl Into<Element<'a, Message>>, on_move: impl Fn(Point) -> Message + 'a, on_drop: impl Fn(Point) -> Message + 'a) -> DragSource<'a, Message> {
    DragSource { content: content.into(), on_move: Box::new(on_move), on_drop: Box::new(on_drop) }
}

#[derive(Default)]
struct DragState {
    /// Where the press was, while the button is down.
    down: Option<Point>,
    dragging: bool,
}

/// How far the pointer goes before a press is a drag (px).
const DRAG_SLOP: f32 = 6.0;

impl<'a, Message: Clone> Widget<Message, Theme, iced::Renderer> for DragSource<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<DragState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(DragState::default())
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
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        let st = tree.state.downcast_mut::<DragState>();
        // A finger drags a colour out like the mouse; the content gets the touch as it was.
        let original = event;
        let finger = as_mouse(event);
        let event = finger.as_ref().unwrap_or(event);
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position_over(layout.bounds()) {
                    st.down = Some(p);
                    st.dragging = false;
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some(d) = st.down {
                    let (dx, dy) = ((position.x - d.x).abs(), (position.y - d.y).abs());
                    if !st.dragging && dy > DRAG_SLOP && dy >= dx {
                        st.dragging = true;
                    }
                    if st.dragging {
                        shell.publish((self.on_move)(*position));
                        shell.capture_event();
                        return;
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let was = std::mem::take(&mut st.dragging);
                st.down = None;
                if was {
                    if let Some(p) = cursor.position() {
                        shell.publish((self.on_drop)(p));
                    }
                    // The content still hears that the button is up (it isn't under the pointer,
                    // so it doesn't click): else it stays pressed and the next click is lost. A
                    // finger is told it was lost (no tap).
                    self.content.as_widget_mut().update(&mut tree.children[0], &for_content(original, true), layout, cursor, renderer, clipboard, shell, viewport);
                    shell.capture_event();
                    return;
                }
            }
            _ => {}
        }
        self.content.as_widget_mut().update(&mut tree.children[0], original, layout, cursor, renderer, clipboard, shell, viewport);
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        if tree.state.downcast_ref::<DragState>().dragging {
            return mouse::Interaction::Grabbing;
        }
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a, Message: Clone + 'a> From<DragSource<'a, Message>> for Element<'a, Message> {
    fn from(w: DragSource<'a, Message>) -> Self {
        Element::new(w)
    }
}

#[cfg(test)]
mod finger_tests {
    use super::*;
    use iced::touch::{Event as T, Finger as Id};

    fn track(f: &mut Finger, e: Event) -> Touch {
        let mut out: Vec<()> = Vec::new();
        let mut shell = Shell::new(&mut out);
        f.track(&e, Rectangle::new(Point::ORIGIN, Size::new(100.0, 100.0)), true, &mut shell)
    }
    fn down(id: u64, x: f32) -> Event {
        Event::Touch(T::FingerPressed { id: Id(id), position: Point::new(x, 50.0) })
    }
    fn moved(id: u64, x: f32) -> Event {
        Event::Touch(T::FingerMoved { id: Id(id), position: Point::new(x, 50.0) })
    }
    fn up(id: u64, x: f32) -> Event {
        Event::Touch(T::FingerLifted { id: Id(id), position: Point::new(x, 50.0) })
    }
    fn frame(after: std::time::Duration) -> Event {
        Event::Window(iced::window::Event::RedrawRequested(std::time::Instant::now() + after))
    }

    #[test]
    fn a_finger_taps_holds_wanders_and_pinches() {
        let mut f = Finger::default();
        assert_eq!(track(&mut f, down(1, 50.0)), Touch::Down(Point::new(50.0, 50.0)));
        assert_eq!(track(&mut f, frame(std::time::Duration::ZERO)), Touch::None, "not held yet");
        assert_eq!(track(&mut f, moved(1, 54.0)), Touch::Move(Point::new(54.0, 50.0)), "a little jitter");
        assert_eq!(track(&mut f, up(1, 54.0)), Touch::Up { at: Point::new(54.0, 50.0), held: false, tap: true });
        assert!(!f.down());

        track(&mut f, down(2, 50.0));
        assert_eq!(track(&mut f, frame(HOLD)), Touch::Hold(Point::new(50.0, 50.0)), "rested long enough");
        assert_eq!(track(&mut f, frame(HOLD * 2)), Touch::None, "once");
        assert!(f.held());
        assert_eq!(track(&mut f, up(2, 50.0)), Touch::Up { at: Point::new(50.0, 50.0), held: true, tap: false });

        track(&mut f, down(3, 50.0));
        track(&mut f, moved(3, 80.0));
        assert_eq!(track(&mut f, frame(HOLD)), Touch::None, "wandered: no hold");
        assert_eq!(track(&mut f, up(3, 80.0)), Touch::Up { at: Point::new(80.0, 50.0), held: false, tap: false }, "and no tap");

        track(&mut f, down(4, 50.0));
        assert_eq!(track(&mut f, down(5, 60.0)), Touch::None, "a second finger");
        assert_eq!(track(&mut f, frame(HOLD)), Touch::None, "a pinch is no hold");
        assert_eq!(track(&mut f, up(5, 60.0)), Touch::None, "the other finger isn't ours");
        assert!(matches!(track(&mut f, up(4, 50.0)), Touch::Up { tap: false, .. }));

        assert_eq!(track(&mut f, down(6, 150.0)), Touch::None, "outside the control");
    }

    #[test]
    fn fingers_stand_for_the_left_button() {
        assert!(matches!(as_mouse(&down(1, 5.0)), Some(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)))));
        assert!(matches!(as_mouse(&moved(1, 5.0)), Some(Event::Mouse(mouse::Event::CursorMoved { .. }))));
        assert!(matches!(as_mouse(&up(1, 5.0)), Some(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)))));
        assert!(as_mouse(&frame(HOLD)).is_none());
        assert!(matches!(&*for_content(&up(1, 5.0), true), Event::Touch(T::FingerLost { .. })), "after a hold the lift is no tap");
        assert!(matches!(&*for_content(&up(1, 5.0), false), Event::Touch(T::FingerLifted { .. })));
    }
}

/// While something is dragged (a library card, 1.0): an invisible layer over the window that
/// reports every move of the pointer (mouse or finger) and its letting go, also when the widget
/// the drag began on is gone (a folder opened under it). It takes nothing from what lies under
/// it: the drop targets still see the pointer come and go.
pub struct Follow<'a, Message> {
    on_move: Box<dyn Fn(Point) -> Message + 'a>,
    on_end: Message,
}

pub fn follow<'a, Message>(on_move: impl Fn(Point) -> Message + 'a, on_end: Message) -> Follow<'a, Message> {
    Follow { on_move: Box::new(on_move), on_end }
}

impl<'a, Message: Clone> Widget<Message, Theme, iced::Renderer> for Follow<'a, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }
    fn update(&mut self, _tree: &mut Tree, event: &Event, _layout: Layout<'_>, _cursor: mouse::Cursor, _renderer: &iced::Renderer, _clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, _viewport: &Rectangle) {
        let finger = as_mouse(event);
        match finger.as_ref().unwrap_or(event) {
            Event::Mouse(mouse::Event::CursorMoved { position }) => shell.publish((self.on_move)(*position)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => shell.publish(self.on_end.clone()),
            _ => {}
        }
    }
    // (No interaction of its own: one would lift the pointer off the targets under it, see
    // iced's Stack; the card held shows the grabbing hand.)
    fn draw(&self, _tree: &Tree, _renderer: &mut iced::Renderer, _theme: &Theme, _style: &renderer::Style, _layout: Layout<'_>, _cursor: mouse::Cursor, _viewport: &Rectangle) {}
}

impl<'a, Message: Clone + 'a> From<Follow<'a, Message>> for Element<'a, Message> {
    fn from(w: Follow<'a, Message>) -> Self {
        Element::new(w)
    }
}
