//! Touch and pen contacts. Every contact is a pointer of its own: it has its
//! own position, hover, capture and drags, which are swapped into the
//! context's pointer fields while its events run. Widgets therefore need no
//! touch code, and two sliders follow two fingers.
//!
//! Event areas hear a tap. A finger drives a widget of the application's own
//! that hears the pointer and is not pressed like a button, and an area that
//! keeps the pointer from all inside it, as it drives a slider.
//!
//! A contact that lands on a `Ui::gesture_area`, and not on a control inside
//! it, presses nothing: it moves, scales and turns whatever the app shows
//! there. A control inside the area is pressed as anywhere else.
//!
//! What differs from a mouse: a press that moves pans the scroll view under
//! it and keeps going after release; a press that rests selects the word under
//! it in a text field, picks up a drag source, or else opens the context menu;
//! there is no hover once the finger lifts, and the keyboard and the caret move
//! only then, so a pan leaves them alone.
use super::*;
use alloc::collections::VecDeque;
use alloc::vec::Vec;

/// Movement that turns a press into a pan, in logical pixels.
const SLOP: f32 = 10.0;
const LONG_PRESS: Duration = Duration::from_millis(500);
/// Logical pixels per second below which a release does not fling and a fling
/// ends.
const FLING_MINIMUM: f32 = 50.0;
/// Seconds in which a fling loses all but 1/e of its speed.
const FLING_DECAY: f32 = 0.325;
/// Positions older than this are dropped from the speed at release, as long
/// as two remain.
const VELOCITY_WINDOW: Duration = Duration::from_millis(100);
/// How soon after a tap, and how near it, a second one is a double tap.
pub(super) const DOUBLE_TAP: Duration = Duration::from_millis(400);
pub(super) const DOUBLE_TAP_NEAR: f32 = 24.0;
/// Logical pixels a second that a flick must reach to be reported as a
/// `Swipe`.
const SWIPE_SPEED: f32 = 350.0;

/// Where a contact is in its life, as reported by the host in `Event::Touch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TouchPhase {
    /// The contact has just touched down.
    Started,
    /// The contact moved while still down.
    Moved,
    /// The contact lifted normally.
    Ended,
    /// The system took the contact away, such as for a gesture of its own.
    Cancelled,
}

/// A quick flick over a gesture area, reported when the finger lifts.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Swipe {
    /// The way the finger was moving just before it lifted: the dominant axis
    /// of the recent movement.
    pub direction: SwipeDirection,
    /// Logical pixels a second.
    pub speed: f32,
}

/// The direction of a [`Swipe`], as the finger travelled in window
/// coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwipeDirection {
    /// The finger travelled toward the left edge.
    Left,
    /// The finger travelled toward the right edge.
    Right,
    /// The finger travelled toward the top edge.
    Up,
    /// The finger travelled toward the bottom edge.
    Down,
}

/// What a pen reports besides where it is. No backend in this repository
/// gives these today; the contact carries them for one that does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Pen {
    /// How far the pen leans along one axis, as the host reports it. Nothing in
    /// the framework reads it; `Context::touches` hands it on.
    pub tilt_x: f32,
    /// How far the pen leans along the other axis, as the host reports it.
    pub tilt_y: f32,
    /// The button on the barrel is held.
    pub barrel: bool,
    /// The other end of the pen is being used.
    pub eraser: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// Down and still within the slop: a tap, a long press or a pan to be.
    Pressing,
    /// A control follows the finger: a slider, a divider, the handle of a
    /// floating dock group, a drag picked up by resting, or a text selection
    /// extended after resting.
    Dragging,
    Panning,
    /// Spent: the long press fired, or another pointer holds the control.
    Held,
    /// One of a gesture area's fingers.
    Gesture(NodeId),
}

/// What happened in a `Ui::gesture_area` since its handler last ran. Moves
/// add up, scales multiply and turns add up over what happened in between. One
/// finger pans; two also scale and turn; a pinch on a trackpad and Ctrl with
/// the wheel scale about the pointer. The mouse pans only where
/// `GestureBuilder::mouse_pans` asked it to.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GestureResponse {
    /// Fingers are down in the area.
    pub active: bool,
    /// Horizontal movement, in logical pixels, of the finger or of the point
    /// between two fingers. Positive is to the right.
    pub pan_x: f32,
    /// Vertical movement, in logical pixels, of the finger or of the point
    /// between two fingers. Positive is downward.
    pub pan_y: f32,
    /// A factor: 1 is no change, 2 is twice as large.
    pub scale: f32,
    /// Clockwise radians.
    pub rotation: f32,
    /// Where the latest change is centred, in logical pixels from the area's
    /// top left corner: under the finger, between two fingers, or under the
    /// mouse pointer.
    pub center: Option<Point>,
    /// A finger that went down and lifted without leaving the slop of 10
    /// logical pixels and with no other finger of the area down, unless a
    /// long press opened a context menu. The point is measured from the
    /// area's top left corner.
    pub tapped: Option<Point>,
    /// A tap within 400 milliseconds and 24 logical pixels of the one before
    /// it, which `tapped` reports as well. The point is measured from the
    /// area's top left corner.
    pub double_tapped: Option<Point>,
    /// A flick, once the finger has lifted: a finger that left the slop and
    /// lifted while moving at 350 logical pixels a second or more.
    pub swipe: Option<Swipe>,
    /// The firmest contact in the area, 0 to 1, where the device reports it.
    pub pressure: Option<f32>,
}

impl Default for GestureResponse {
    fn default() -> Self {
        Self {
            active: false,
            pan_x: 0.0,
            pan_y: 0.0,
            scale: 1.0,
            rotation: 0.0,
            center: None,
            tapped: None,
            double_tapped: None,
            swipe: None,
            pressure: None,
        }
    }
}

impl GestureResponse {
    /// Whether anything moved, scaled or turned: a pan other than zero, a
    /// `scale` other than 1 or a `rotation` other than zero. Taps, swipes and
    /// `pressure` are not counted.
    #[must_use]
    pub fn changed(&self) -> bool {
        self.pan_x != 0.0 || self.pan_y != 0.0 || self.scale != 1.0 || self.rotation != 0.0
    }
}

pub(super) struct Touch {
    // The pointer state widgets read, swapped in while this contact's events run.
    pub(super) pointer: super::pointer::PointerState,

    mode: Mode,
    /// What it went down on.
    on: Option<NodeId>,
    start: Point,
    last: Point,
    since: Duration,
    /// Recent positions, for the speed at release.
    samples: VecDeque<(Duration, Point)>,
    force: Option<f32>,
    pen: Option<Pen>,
    /// Left the slop, so neither a tap nor a long press any more.
    travelled: bool,
    /// The long press had its chance.
    rested: bool,
    /// What hears all of the finger through its areas, see `takes_finger`.
    drives: Option<NodeId>,
    /// The press is on text and not made yet: a pan would move the caret.
    waits: bool,
    /// Where the press would put the keyboard, once it is not a pan.
    focus: Option<Option<NodeId>>,
    /// What a pan moves, innermost first: what scrolls where it started.
    pans: Vec<NodeId>,
}

/// A drag of the primary mouse button in a gesture area that lets the mouse pan.
pub(super) struct MousePan {
    area: NodeId,
    last: Point,
}

pub(super) struct Fling {
    /// What the finger moved, which keeps moving.
    pans: Vec<NodeId>,
    velocity: Point,
    last: Duration,
}

impl Context {
    /// Exchanges the context's pointer state with a contact's. Called in
    /// pairs around whatever should see the contact as the pointer.
    pub(super) fn swap_touch(&mut self, touch: &mut Touch) {
        core::mem::swap(&mut self.pointer, &mut touch.pointer);
    }

    /// Runs `events` with the contact as the pointer.
    pub(super) fn as_touch(
        &mut self,
        touch: &mut Touch,
        events: impl FnOnce(&mut Self) -> bool,
    ) -> bool {
        // The hover may be of a node a declaration has taken away since.
        touch.pointer.hovered = touch
            .pointer
            .hovered
            .filter(|id| self.attached(*id) && self.nodes[id].takes_pointer());
        self.swap_touch(touch);
        self.touch.touching = true;
        let handled = events(self);
        self.touch.touching = false;
        self.swap_touch(touch);
        handled
    }

    /// Lets go without activating anything. Runs as the contact.
    fn release_press(&mut self) -> bool {
        let held = [self.pointer.captured.take(), self.pointer.hovered.take()];
        for id in held.into_iter().flatten() {
            self.invalidate_paint(id);
        }
        self.pointer.dock_drag = None;
        self.release_thumb();
        self.pointer.track_hold = None;
        self.cancel_drag() | held.iter().any(Option::is_some)
    }

    /// An area keeps `event` from the widgets. A release may be of a press
    /// from before it kept any: what holds that one hears of no other.
    pub(super) fn kept_by_area(&mut self, event: &Event) {
        if matches!(event, Event::PointerUp { .. }) {
            self.end_mouse_pan();
            self.release_press();
            self.update_hover();
            self.pending |= Dirty::PAINT;
        }
        self.note_focus();
    }

    /// Whether some contact presses `id`, for its pressed appearance.
    pub(super) fn touch_pressed(&self, id: NodeId) -> bool {
        self.touch
            .touches
            .values()
            .any(|touch| touch.pointer.captured == Some(id) && touch.pointer.hovered == Some(id))
    }

    pub(super) fn touch_wake(&self) -> Option<Duration> {
        self.touch
            .touches
            .values()
            .filter(|touch| touch.awaits_long_press())
            .map(|touch| touch.since + LONG_PRESS)
            .min()
    }

    pub(super) fn flinging(&self) -> bool {
        self.touch.fling.is_some()
    }

    pub(super) fn stop_touches(&mut self) {
        self.touch.fling = None;
        self.end_mouse_pan();
        for (_, mut touch) in core::mem::take(&mut self.touch.touches) {
            self.take_away(&mut touch);
        }
    }

    /// The area hears that the button is up.
    fn end_mouse_pan(&mut self) -> bool {
        let Some(pan) = self.touch.mouse_pan.take() else {
            return false;
        };
        self.gesture(pan.area, pan.last, |_, _| {})
    }

    /// Ends every press that a modal dialog has opened over, as the window does
    /// when it loses the focus: what is beneath hears no more of it, and the
    /// dialog nothing.
    pub(super) fn end_presses_under_dialog(&mut self) {
        // What is gone is not known to have been beneath it.
        let under = |context: &Self, id: Option<NodeId>| {
            id.is_some_and(|id| context.nodes.contains_key(&id) && context.under_dialog(id))
        };
        if under(self, self.pointer.pressed_on) {
            self.end_press_for_areas();
        }
        if under(self, self.touch.mouse_pan.as_ref().map(|pan| pan.area)) {
            self.end_mouse_pan();
        }
        for (id, mut touch) in core::mem::take(&mut self.touch.touches) {
            if under(self, touch.on) {
                self.take_away(&mut touch);
            } else {
                self.touch.touches.insert(id, touch);
            }
        }
    }

    /// Lets go of a contact that will not be lifted.
    fn take_away(&mut self, touch: &mut Touch) {
        if let Mode::Gesture(area) = touch.mode {
            self.gesture(area, touch.last_seen(), |_, _| {});
        }
        let drives = touch.drives.is_some();
        self.as_touch(touch, |context| {
            // An area that heard the press must hear that it ended.
            if drives {
                context.travelled(&Event::pointer_up());
            }
            context.release_press()
        });
    }

    /// A finger's event, which the areas hear as they do the mouse's when
    /// `heard`.
    fn finger_event(&mut self, heard: bool, event: Event) -> bool {
        let handled = heard && self.travelled(&event) || self.handle_event(event.clone());
        self.double_clicked(&event);
        handled
    }

    /// What a press held back until it was known not to be a pan. What it was
    /// on may be gone, disabled or hidden since.
    fn land(&mut self, waits: bool, focus: Option<Option<NodeId>>) {
        if waits {
            self.handle_event(Event::pointer_down());
        }
        if let Some(focus) = focus {
            let takes = |id: &NodeId| self.attached(*id) && self.nodes[id].focusable();
            self.give_keyboard(focus.filter(takes));
        }
    }

    /// Moves what a pan started on, wherever it has got to, and nothing that
    /// has come to be there since. A dialog over it, or its tab giving way to
    /// another, ends that.
    fn pan(&mut self, nodes: &mut Vec<NodeId>, x: f32, y: f32) -> bool {
        nodes.retain(|id| self.attached(*id) && !self.under_dialog(*id));
        let vertical = y != 0.0 && self.scroll_first(nodes, y);
        let horizontal = x != 0.0 && self.scroll_x_first(nodes, x);
        vertical || horizontal
    }

    fn give_keyboard(&mut self, to: Option<NodeId>) {
        if let Some(id) = to {
            self.focus_in_place(id);
        } else if let Some(old) = self.focus.current.take() {
            self.cancel_compositions_except(None);
            self.invalidate_paint(old);
            self.pending |= Dirty::ACCESSIBILITY;
        }
    }

    pub(super) fn touch_event(
        &mut self,
        id: u64,
        phase: TouchPhase,
        position: Point,
        force: Option<f32>,
        pen: Option<Pen>,
    ) -> bool {
        let handled = match phase {
            TouchPhase::Started => self.touch_started(id, position, force, pen),
            TouchPhase::Moved => self.touch_moved(id, position, force, pen),
            TouchPhase::Ended => self.touch_ended(id, position),
            TouchPhase::Cancelled => self.touch.touches.remove(&id).is_some_and(|mut touch| {
                self.take_away(&mut touch);
                true
            }),
        };
        if handled {
            self.pending |= Dirty::PAINT;
        }
        handled
    }

    fn touch_started(
        &mut self,
        id: u64,
        position: Point,
        force: Option<f32>,
        pen: Option<Pen>,
    ) -> bool {
        self.touch.fling = None;
        // A contact the host never ended must not leave its press behind.
        if let Some(mut stale) = self.touch.touches.remove(&id) {
            self.take_away(&mut stale);
        }
        let mut touch = Touch {
            pointer: super::pointer::PointerState::default(),
            mode: Mode::Pressing,
            on: self.deepest_at(position),
            start: position,
            last: position,
            since: self.now,
            samples: VecDeque::from([(self.now, position)]),
            force,
            pen,
            travelled: false,
            rested: false,
            drives: None,
            waits: false,
            focus: None,
            pans: Vec::new(),
        };
        let target = self.hit_test(position);
        if let Some(area) = self.gesture_area_at(position, target) {
            touch.mode = Mode::Gesture(area);
            self.touch.touches.insert(id, touch);
            // The area reports that fingers are down, even before they move.
            self.gesture(area, position, |_, _| {});
            return true;
        }
        // One pointer per control: a second finger on a slider that is being
        // dragged would fight the first. Decided before the press, which
        // already moves a slider.
        let driven = self.takes_finger(position);
        let taken = match driven {
            // Not by the capture, which what scrolls around the widget holds.
            Some(widget) => {
                self.pointer
                    .pressed_on
                    .is_some_and(|on| self.path_to(on).contains(&widget))
                    || self
                        .touch
                        .touches
                        .values()
                        .any(|other| other.drives == driven)
            }
            None => {
                target.is_some()
                    && (self.pointer.captured == target
                        || self
                            .touch
                            .touches
                            .values()
                            .any(|other| other.pointer.captured == target))
            }
        };
        if taken {
            touch.mode = Mode::Held;
            self.touch.touches.insert(id, touch);
            return false;
        }
        let drives = driven.is_some();
        let waits = !drives
            && target.is_some_and(|id| {
                let node = &self.nodes[&id];
                node.editor.is_some() || matches!(node.kind, Kind::TextArea | Kind::RichEditor)
            });
        let (mut follows, mut focus) = (drives, None);
        self.as_touch(&mut touch, |context| {
            context.finger_event(drives, Event::pointer_moved(position));
            if waits {
                return true;
            }
            let before = context.focus.current;
            context.touch.may_pan = true;
            context.finger_event(drives, Event::pointer_down());
            context.touch.may_pan = false;
            follows |= context.pointer.scrollbar_grab.is_some()
                || context.pointer.track_hold.is_some()
                || context.pointer.captured.is_some_and(|id| {
                    let node = &context.nodes[&id];
                    matches!(node.kind, Kind::Slider | Kind::Divider)
                        || node.handle()
                        || matches!(node.control, Control::GridScrollbar { .. })
                });
            // A finger that may be starting a pan takes the keyboard nowhere.
            if context.focus.current != before {
                if follows {
                    context.cancel_compositions_except(context.focus.current);
                } else {
                    focus = Some(context.focus.current);
                    context.touch.may_pan = true;
                    context.give_keyboard(before);
                    context.touch.may_pan = false;
                }
            }
            true
        });
        (touch.drives, touch.waits, touch.focus) = (driven, waits, focus);
        if follows {
            touch.mode = Mode::Dragging;
        }
        self.touch.touches.insert(id, touch);
        true
    }

    fn touch_moved(
        &mut self,
        id: u64,
        position: Point,
        force: Option<f32>,
        pen: Option<Pen>,
    ) -> bool {
        let Some(mut touch) = self.touch.touches.remove(&id) else {
            return false;
        };
        (touch.force, touch.pen) = (force, pen);
        touch.samples.push_back((self.now, position));
        while touch
            .samples
            .front()
            .is_some_and(|(at, _)| self.now.saturating_sub(*at) > VELOCITY_WINDOW)
            && touch.samples.len() > 2
        {
            touch.samples.pop_front();
        }
        let (dx, dy) = (position.x - touch.start.x, position.y - touch.start.y);
        touch.travelled |= dx * dx + dy * dy > SLOP * SLOP;
        if touch.mode == Mode::Pressing && touch.travelled {
            // The finger travels, so this was never a tap: whatever it
            // pressed is let go, and from here on it moves the content.
            self.as_touch(&mut touch, Self::release_press);
            touch.mode = Mode::Panning;
            touch.last = touch.start;
            touch.pans = self.scrolling_at(touch.start);
        }
        let handled = match touch.mode {
            Mode::Pressing | Mode::Held => false,
            Mode::Gesture(area) => {
                // A lone finger waits out the slop, then catches up; with a
                // second finger down nothing is a tap any more.
                let partner = self.gesture_partner(area);
                if touch.travelled || partner.is_some() {
                    let from = core::mem::replace(&mut touch.last, position);
                    self.gesture_moved(area, from, position, partner)
                } else {
                    false
                }
            }
            Mode::Dragging => {
                let drives = touch.drives.is_some();
                self.as_touch(&mut touch, |context| {
                    context.finger_event(drives, Event::pointer_moved(position))
                })
            }
            Mode::Panning => {
                let (x, y) = (touch.last.x - position.x, touch.last.y - position.y);
                touch.last = position;
                self.pan(&mut touch.pans, x, y)
            }
        };
        self.touch.touches.insert(id, touch);
        handled
    }

    fn touch_ended(&mut self, id: u64, position: Point) -> bool {
        let Some(mut touch) = self.touch.touches.remove(&id) else {
            return false;
        };
        // A tap is what the areas that the finger does not drive hear of it.
        let drives = touch.drives.is_some();
        let tap = !touch.travelled && !touch.rested;
        let (waits, focus) = (core::mem::take(&mut touch.waits), touch.focus.take());
        let hear_tap = |context: &mut Self| {
            if tap && !drives {
                context.travelled(&Event::pointer_moved(position));
                context.travelled(&Event::pointer_down());
            }
        };
        match touch.mode {
            // What it landed on is what it taps.
            Mode::Pressing if self.tapped_again(touch.start, self.hit_test(touch.start)) => {
                // A second tap selects the word under it and opens a row, as a
                // double click does, and otherwise behaves like the first.
                let start = touch.start;
                self.as_touch(&mut touch, |context| {
                    context.land(waits, focus);
                    hear_tap(context);
                    context.input.press_count = 2;
                    context.finger_event(true, Event::pointer_up());
                    context.input.press_count = 1;
                    context.select_word_at(start)
                });
            }
            Mode::Pressing | Mode::Dragging => {
                let dragging = touch.mode == Mode::Dragging;
                self.as_touch(&mut touch, |context| {
                    context.land(waits, focus);
                    if dragging {
                        context.finger_event(drives, Event::pointer_moved(position));
                    }
                    hear_tap(context);
                    context.finger_event(drives || tap, Event::pointer_up());
                    true
                });
            }
            Mode::Panning if !self.config.reduced_motion => {
                let (first, latest) = (touch.samples.front(), touch.samples.back());
                if let (Some((from, start)), Some((to, end))) = (first, latest) {
                    let seconds = to.saturating_sub(*from).as_secs_f32();
                    // The content moves against the finger.
                    let velocity = Point {
                        x: (start.x - end.x) / seconds.max(0.001),
                        y: (start.y - end.y) / seconds.max(0.001),
                    };
                    // A finger that rested before it lifted throws nothing.
                    if seconds > 0.0
                        && self.now.saturating_sub(*to) <= VELOCITY_WINDOW
                        && velocity.x.hypot(velocity.y) >= FLING_MINIMUM
                    {
                        self.touch.fling = Some(Fling {
                            pans: core::mem::take(&mut touch.pans),
                            velocity,
                            last: self.now,
                        });
                    }
                }
            }
            Mode::Gesture(area) => {
                let alone = self.gesture_partner(area).is_none();
                // And that they are up, with `active` read at delivery.
                self.gesture(area, position, |_, _| {});
                if !touch.travelled && alone {
                    let again = self.tapped_again(position, Some(area));
                    self.gesture(area, position, |gesture, local| {
                        gesture.tapped = Some(local);
                        if again {
                            gesture.double_tapped = Some(local);
                        }
                    });
                } else if alone && let Some(swipe) = touch.swipe(self.now) {
                    self.gesture(area, position, |gesture, _| gesture.swipe = Some(swipe));
                }
            }
            Mode::Panning | Mode::Held => {}
        }
        // No hover is left behind where the finger was.
        self.as_touch(&mut touch, Self::release_press);
        true
    }

    /// The part of touch that happens by the clock: long presses and flings.
    pub(crate) fn update_touches(&mut self) {
        self.update_long_presses();
        self.update_flings();
    }

    /// Long presses that came due. A menu one opens is declared by the view,
    /// so it is due to declare.
    pub(crate) fn update_long_presses(&mut self) {
        let due: Vec<u64> = self
            .touch
            .touches
            .iter()
            .filter(|(_, touch)| touch.awaits_long_press() && self.now >= touch.since + LONG_PRESS)
            .map(|(id, _)| *id)
            .collect();
        for id in due {
            let mut touch = self.touch.touches.remove(&id).unwrap();
            let at = touch.start;
            touch.rested = true;
            if let Mode::Gesture(area) = touch.mode {
                // A canvas keeps its finger unless a menu really opened:
                // resting before a pan is how people aim.
                let alone = self.gesture_partner(area).is_none();
                if alone
                    && self.as_touch(&mut touch, |context| {
                        context.handle_event(Event::ContextMenu(at))
                    })
                {
                    touch.mode = Mode::Held;
                    self.pending |= Dirty::PAINT;
                    self.redeclare.view_stale = true;
                }
                self.touch.touches.insert(id, touch);
                continue;
            }
            let (waits, focus) = (core::mem::take(&mut touch.waits), touch.focus.take());
            self.as_touch(&mut touch, |context| {
                context.land(waits, focus);
                true
            });
            // Resting in text selects the word and keeps the press, so the
            // drag that follows extends the selection.
            if self.as_touch(&mut touch, |context| context.select_word_at(at)) {
                touch.mode = Mode::Dragging;
                self.touch.touches.insert(id, touch);
                self.pending |= Dirty::PAINT;
                continue;
            }
            touch.mode = Mode::Held;
            self.as_touch(&mut touch, |context| {
                // Resting on something draggable picks it up; anywhere else
                // it asks for the context menu, as a right click would.
                if let Some(drag) = &mut context.pointer.drag {
                    drag.active = true;
                    let source = drag.source;
                    context.pointer.captured = None;
                    context.invalidate_paint(source);
                    context.pending |= Dirty::ACCESSIBILITY;
                    return true;
                }
                context.release_press();
                context.handle_event(Event::ContextMenu(at))
            });
            if touch.pointer.drag.is_some() {
                touch.mode = Mode::Dragging;
            } else {
                // A context menu, if one opened, is declared by the view.
                self.redeclare.view_stale = true;
            }
            self.touch.touches.insert(id, touch);
            self.pending |= Dirty::PAINT;
        }
        // The keyboard may have moved, with no event to follow.
        self.note_focus();
    }

    fn update_flings(&mut self) {
        let Some(mut fling) = self.touch.fling.take() else {
            return;
        };
        let seconds = self.now.saturating_sub(fling.last).as_secs_f32();
        if seconds <= 0.0 {
            self.touch.fling = Some(fling);
            return;
        }
        fling.last = self.now;
        // Speed decays exponentially; this is the distance covered meanwhile.
        let decay = (-seconds / FLING_DECAY).exp();
        let travel = FLING_DECAY * (1.0 - decay);
        let (x, y) = (fling.velocity.x * travel, fling.velocity.y * travel);
        fling.velocity.x *= decay;
        fling.velocity.y *= decay;
        self.take_plain_scroll();
        let moved = self.pan(&mut fling.pans, x, y);
        // A list declares its rows by its offset: without a declaration a
        // fling would run past the rows there are.
        if !self.take_plain_scroll() && moved {
            self.redeclare.view_stale = true;
        }
        // Against the end of the content there is nothing left to do.
        if moved && fling.velocity.x.hypot(fling.velocity.y) >= FLING_MINIMUM {
            self.touch.fling = Some(fling);
        }
    }

    /// Whether contact `id` is moving the content.
    pub(super) fn panning(&self, id: u64) -> bool {
        self.touch
            .touches
            .get(&id)
            .is_some_and(|touch| touch.mode == Mode::Panning)
    }

    /// What contact `id` holds while it may still be a tap.
    pub(super) fn pressed_by(&self, id: u64) -> Option<NodeId> {
        let touch = self.touch.touches.get(&id)?;
        touch
            .pointer
            .captured
            .filter(|_| touch.mode == Mode::Pressing)
    }

    /// Contacts that are down: their id, position, pressure from 0 to 1 where
    /// the device reports it, and what a pen reports.
    pub fn touches(&self) -> impl Iterator<Item = (u64, Point, Option<f32>, Option<Pen>)> + '_ {
        self.touch
            .touches
            .iter()
            .map(|(id, touch)| (*id, touch.last_seen(), touch.force, touch.pen))
    }
}

impl Context {
    /// Whether this tap follows another on `node` soon enough and near enough.
    /// A tap that does not is recorded, so that the next one can follow it; one
    /// that does is not, so that a third tap starts again.
    fn tapped_again(&mut self, position: Point, node: Option<NodeId>) -> bool {
        let again = self.touch.last_tap.is_some_and(|(when, at, on)| {
            on == node
                && self.now.saturating_sub(when) <= DOUBLE_TAP
                && (at.x - position.x).hypot(at.y - position.y) <= DOUBLE_TAP_NEAR
        });
        // A third tap starts again rather than counting as another double.
        self.touch.last_tap = (!again).then_some((self.now, position, node));
        again
    }

    /// Selects the word a contact rested or tapped twice on, where there is a
    /// single-line field or selectable text to select in. After a rest the
    /// press is kept, so the drag that follows extends the selection.
    fn select_word_at(&mut self, position: Point) -> bool {
        let Some(id) = self.hit_test(position) else {
            return false;
        };
        if !self
            .nodes
            .get(&id)
            .is_some_and(|node| node.editor.is_some())
        {
            return false;
        }
        self.focus_in_place(id);
        // The word a double click takes.
        self.select_around(id, position, false);
        true
    }

    /// The gesture area a new contact at `position` belongs to. A control
    /// inside the area is pressed as anywhere else, and whatever lies over
    /// the area (a popup, a dialog) keeps the contact from it.
    fn gesture_area_at(&self, position: Point, target: Option<NodeId>) -> Option<NodeId> {
        let area = self.node_at(position, |node| {
            node.kind == Kind::GestureArea && node.enabled
        })?;
        let Some(target) = target else {
            return Some(area);
        };
        // Only something the area sits in may be under the finger as well.
        let mut ancestor = self.nodes[&area].parent;
        while let Some(id) = ancestor {
            if id == target {
                return Some(area);
            }
            ancestor = self.nodes[&id].parent;
        }
        None
    }

    /// The other finger of the area that has the lowest id, if there is one,
    /// and the position it was last counted at. A third finger moves the
    /// picture against that one only.
    fn gesture_partner(&self, area: NodeId) -> Option<Point> {
        self.touch
            .touches
            .iter()
            .filter(|(_, touch)| touch.mode == Mode::Gesture(area))
            .min_by_key(|(id, _)| **id)
            .map(|(_, touch)| touch.last)
    }

    /// Adds to what the area's handler is sent next.
    fn gesture(
        &mut self,
        area: NodeId,
        center: Point,
        change: impl FnOnce(&mut GestureResponse, Point),
    ) -> bool {
        let Some(node) = self.nodes.get(&area) else {
            return false;
        };
        let zoom = node.zoom;
        let local = Point {
            x: (center.x - node.bounds.x) / zoom,
            y: (center.y - node.bounds.y) / zoom,
        };
        self.note_update(area);
        let update = self
            .dispatch
            .updates
            .entry(area)
            .or_insert_with(|| ControlUpdate::Gesture(GestureResponse::default()));
        if let ControlUpdate::Gesture(gesture) = update {
            gesture.center = Some(local);
            let (x, y) = (gesture.pan_x, gesture.pan_y);
            change(gesture, local);
            // A pan is told in the area's own pixels too.
            gesture.pan_x = x + (gesture.pan_x - x) / zoom;
            gesture.pan_y = y + (gesture.pan_y - y) / zoom;
        }
        true
    }

    fn gesture_moved(
        &mut self,
        area: NodeId,
        from: Point,
        to: Point,
        partner: Option<Point>,
    ) -> bool {
        let Some(partner) = partner else {
            return self.gesture(area, to, |gesture, _| {
                gesture.pan_x += to.x - from.x;
                gesture.pan_y += to.y - from.y;
            });
        };
        let middle = Point {
            x: (to.x + partner.x) / 2.0,
            y: (to.y + partner.y) / 2.0,
        };
        let (before, after) = (
            (from.x - partner.x, from.y - partner.y),
            (to.x - partner.x, to.y - partner.y),
        );
        let (length_before, length_after) = (before.0.hypot(before.1), after.0.hypot(after.1));
        self.gesture(area, middle, |gesture, _| {
            // The point between the fingers moves half as far as one of them.
            gesture.pan_x += (to.x - from.x) / 2.0;
            gesture.pan_y += (to.y - from.y) / 2.0;
            // Fingers on top of each other have no direction to speak of.
            if length_before > 1.0 && length_after > 1.0 {
                gesture.scale *= length_after / length_before;
                let turn = after.1.atan2(after.0) - before.1.atan2(before.0);
                gesture.rotation += (turn + core::f32::consts::PI)
                    .rem_euclid(core::f32::consts::TAU)
                    - core::f32::consts::PI;
            }
        })
    }

    /// A pinch or a turn from a trackpad, or Ctrl with the wheel: applied to
    /// the gesture area under the mouse pointer, if there is one.
    pub(super) fn pointer_gesture(&mut self, factor: f32, radians: f32) -> bool {
        let Some(position) = self.pointer.position else {
            return false;
        };
        let Some(area) = self.gesture_area_at(position, self.under_the_edges(position)) else {
            return false;
        };
        if !factor.is_finite() || factor <= 0.0 || !radians.is_finite() {
            return false;
        }
        self.pending |= Dirty::PAINT;
        self.gesture(area, position, |gesture, _| {
            gesture.scale *= factor;
            gesture.rotation += radians;
        })
    }

    /// What the wheel or a pinch at `position` is for. The edges that resize a
    /// window take presses only.
    fn under_the_edges(&self, position: Point) -> Option<NodeId> {
        let hit = self.hit_test(position)?;
        if !self.nodes[&hit].resize_grip() {
            return Some(hit);
        }
        self.topmost_at(position, |node| {
            !node.resize_grip() && (node.takes_pointer() || self.covers(node))
        })
    }

    /// What the mouse does to a gesture area that it pans: the primary button
    /// pans while it is held, and the wheel pans. Whether the area heard of it,
    /// which makes the view stale.
    pub(super) fn mouse_pan(&mut self, event: &Event) -> bool {
        let under = |context: &Self, target: fn(&Self, Point) -> Option<NodeId>| {
            let at = context.pointer.position?;
            let area = context.gesture_area_at(at, target(context, at))?;
            let pans = context.nodes[&area].control == Control::GestureArea { mouse_pans: true };
            pans.then_some((area, at))
        };
        let heard = match *event {
            Event::PointerDown {
                button: PointerButton::Primary,
                ..
            } => {
                let Some((area, at)) = under(self, Self::hit_test) else {
                    return false;
                };
                self.touch.mouse_pan = Some(MousePan { area, last: at });
                // The area reports that the button is down, even before it moves.
                self.gesture(area, at, |_, _| {})
            }
            Event::PointerMoved { position, .. } => {
                let Some(pan) = &mut self.touch.mouse_pan else {
                    return false;
                };
                let (area, from) = (pan.area, core::mem::replace(&mut pan.last, position));
                from != position && self.gesture_moved(area, from, position, None)
            }
            Event::PointerUp {
                button: PointerButton::Primary,
                ..
            } => self.end_mouse_pan(),
            Event::Scroll {
                delta_x, delta_y, ..
            } if delta_x.is_finite() && delta_y.is_finite() && (delta_x, delta_y) != (0.0, 0.0) => {
                let Some((area, at)) = under(self, Self::under_the_edges) else {
                    return false;
                };
                // Content follows the wheel as a page does: down moves it up.
                self.gesture(area, at, |gesture, _| {
                    gesture.pan_x -= delta_x;
                    gesture.pan_y -= delta_y;
                })
            }
            _ => false,
        };
        self.redeclare.view_stale |= heard;
        heard
    }

    /// Whether fingers are down in the area, and the firmest of them.
    pub(crate) fn gesture_contacts(&self, area: NodeId) -> (bool, Option<f32>) {
        let mut contacts = self
            .touch
            .touches
            .values()
            .filter(|touch| touch.mode == Mode::Gesture(area))
            .peekable();
        let mouse = self
            .touch
            .mouse_pan
            .as_ref()
            .is_some_and(|pan| pan.area == area);
        (
            mouse || contacts.peek().is_some(),
            contacts.filter_map(|touch| touch.force).reduce(f32::max),
        )
    }
}

impl Touch {
    /// The flick this contact ended with, when it was quick enough and
    /// clearly along one axis.
    fn swipe(&self, now: Duration) -> Option<Swipe> {
        let (first, last) = (self.samples.front()?, self.samples.back()?);
        let seconds = last.0.saturating_sub(first.0).as_secs_f32();
        if seconds <= 0.0 || now.saturating_sub(last.0) > VELOCITY_WINDOW {
            return None;
        }
        let (dx, dy) = (
            (last.1.x - first.1.x) / seconds,
            (last.1.y - first.1.y) / seconds,
        );
        let (speed, sideways) = (dx.hypot(dy), dx.abs() > dy.abs());
        if speed < SWIPE_SPEED {
            return None;
        }
        Some(Swipe {
            direction: match (sideways, dx > 0.0, dy > 0.0) {
                (true, true, _) => SwipeDirection::Right,
                (true, false, _) => SwipeDirection::Left,
                (false, _, true) => SwipeDirection::Down,
                (false, _, false) => SwipeDirection::Up,
            },
            speed,
        })
    }

    fn awaits_long_press(&self) -> bool {
        !self.rested && !self.travelled && matches!(self.mode, Mode::Pressing | Mode::Gesture(_))
    }

    fn last_seen(&self) -> Point {
        self.samples.back().map_or(self.start, |(_, point)| *point)
    }
}
