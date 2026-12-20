//! Animation vocabulary: easing, transitions, visual transforms, enter/exit
//! effects and keyframes. The retained engine lives in `tree::animation_state`.
// Needed where `core` lacks the method (the MSRV); unused where `core` has it.
#[cfg(not(feature = "std"))]
#[allow(
    unused_imports,
    reason = "newer compilers have these float methods in `core`; older ones, down to the MSRV, need the trait"
)]
use crate::float::FloatExt as _;
use alloc::vec;
use alloc::vec::Vec;
use core::time::Duration;
use glassmere_scene::{Affine, Color, Corners, Point, Rect};

/// A timing curve that turns linear progress through a duration into eased
/// progress. [`Easing::apply`] evaluates it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Easing {
    /// Constant speed: eased progress equals linear progress.
    Linear,
    /// Starts slowly and speeds up. The same curve as
    /// `CubicBezier(0.42, 0.0, 1.0, 1.0)`.
    EaseIn,
    /// Starts quickly and slows down towards the end. The same curve as
    /// `CubicBezier(0.0, 0.0, 0.58, 1.0)`. This is the default of
    /// [`Transition::new`].
    EaseOut,
    /// Slow at both ends, fast in the middle. The same curve as
    /// `CubicBezier(0.42, 0.0, 0.58, 1.0)`.
    EaseInOut,
    /// A cubic Bezier curve from (0, 0) to (1, 1) with the control points
    /// `(x1, y1)` and `(x2, y2)`, given in the order `x1, y1, x2, y2`. The x
    /// values are clamped to 0..=1; the y values are not, so a curve can go
    /// outside 0..=1.
    CubicBezier(f32, f32, f32, f32),
}

impl Easing {
    /// Maps linear progress in 0..=1 to eased progress. A `t` outside 0..=1 is
    /// clamped to it first.
    #[must_use]
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        let (x1, y1, x2, y2) = match self {
            Self::Linear => return t,
            Self::EaseIn => (0.42, 0.0, 1.0, 1.0),
            Self::EaseOut => (0.0, 0.0, 0.58, 1.0),
            Self::EaseInOut => (0.42, 0.0, 0.58, 1.0),
            Self::CubicBezier(x1, y1, x2, y2) => (x1.clamp(0.0, 1.0), y1, x2.clamp(0.0, 1.0), y2),
        };
        let bezier = |a: f32, b: f32, s: f32| {
            let inverse = 1.0 - s;
            3.0 * inverse * inverse * s * a + 3.0 * inverse * s * s * b + s * s * s
        };
        // x(s) is monotonic for clamped control points, so bisection converges.
        let (mut low, mut high) = (0.0_f32, 1.0_f32);
        for _ in 0..24 {
            let middle = (low + high) / 2.0;
            if bezier(x1, x2, middle) < t {
                low = middle;
            } else {
                high = middle;
            }
        }
        bezier(y1, y2, (low + high) / 2.0)
    }
}

/// How a property change is animated.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct Transition {
    /// How long the change takes once it starts, not counting `delay`. With a
    /// zero duration the new value appears all at once, when the delay has
    /// passed.
    pub duration: Duration,
    /// The timing curve applied to the progress through `duration`.
    pub easing: Easing,
    /// How long to wait after the change before the animation starts, showing
    /// the old value meanwhile; this holds for a zero `duration` too, which
    /// then switches to the new value when the delay has passed.
    pub delay: Duration,
}

impl Transition {
    /// An ease-out transition lasting `milliseconds`.
    pub fn new(milliseconds: u64) -> Self {
        Self {
            duration: Duration::from_millis(milliseconds),
            easing: Easing::EaseOut,
            delay: Duration::ZERO,
        }
    }
    /// Replaces the timing curve (the default from [`Transition::new`] is
    /// [`Easing::EaseOut`]).
    pub fn easing(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }
    /// Sets the delay before the transition starts, in milliseconds.
    pub fn delay(mut self, milliseconds: u64) -> Self {
        self.delay = Duration::from_millis(milliseconds);
        self
    }

    /// Eased progress at `elapsed` since the start, and whether it finished.
    pub(crate) fn progress(&self, elapsed: Duration) -> (f32, bool) {
        if elapsed < self.delay {
            return (0.0, false);
        }
        let active = elapsed - self.delay;
        if active >= self.duration {
            return (1.0, true);
        }
        let linear = active.as_secs_f32() / self.duration.as_secs_f32();
        (self.easing.apply(linear), false)
    }
}

/// A visual-only transform about the node's center. Hit testing, focus and
/// accessibility keep using layout bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    /// Offset `(x, y)` added to the node's painted position, in logical pixels.
    /// Positive `x` moves right and positive `y` moves down.
    pub translate: (f32, f32),
    /// Scale factors `(x, y)` about the node's center. `(1.0, 1.0)` leaves the
    /// size unchanged.
    pub scale: (f32, f32),
    /// Clockwise degrees.
    pub rotate: f32,
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform {
    /// No translation, a scale of 1 and no rotation. This is the [`Default`]
    /// value.
    pub const IDENTITY: Self = Self {
        translate: (0.0, 0.0),
        scale: (1.0, 1.0),
        rotate: 0.0,
    };

    /// A transform that only moves the node by `x` and `y` logical pixels.
    #[must_use]
    pub fn translate(x: f32, y: f32) -> Self {
        Self {
            translate: (x, y),
            ..Self::IDENTITY
        }
    }
    /// A transform that scales the node by `factor` on both axes about its
    /// center.
    #[must_use]
    pub fn scale(factor: f32) -> Self {
        Self {
            scale: (factor, factor),
            ..Self::IDENTITY
        }
    }
    /// A transform that rotates the node by `degrees` clockwise about its
    /// center.
    #[must_use]
    pub fn rotate(degrees: f32) -> Self {
        Self {
            rotate: degrees,
            ..Self::IDENTITY
        }
    }

    /// Whether this equals [`Transform::IDENTITY`].
    #[must_use]
    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    pub(crate) fn lerp(self, to: Self, t: f32) -> Self {
        Self {
            translate: (
                lerp(self.translate.0, to.translate.0, t),
                lerp(self.translate.1, to.translate.1, t),
            ),
            scale: (
                lerp(self.scale.0, to.scale.0, t),
                lerp(self.scale.1, to.scale.1, t),
            ),
            rotate: lerp(self.rotate, to.rotate, t),
        }
    }

    /// `self` followed by `other`, componentwise (adequate for effects).
    pub(crate) fn combined(self, other: Self) -> Self {
        Self {
            translate: (
                self.translate.0 + other.translate.0,
                self.translate.1 + other.translate.1,
            ),
            scale: (self.scale.0 * other.scale.0, self.scale.1 * other.scale.1),
            rotate: self.rotate + other.rotate,
        }
    }

    /// The scene matrix for a node occupying `bounds`.
    pub(crate) fn to_affine(self, bounds: Rect) -> Affine {
        let center = Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        };
        Affine::scale(self.scale.0, self.scale.1)
            .then(Affine::rotate(self.rotate))
            .about(center)
            .then(Affine::translate(self.translate.0, self.translate.1))
    }
}

/// The state a node animates from when it appears (`Style::enter`) or to when
/// it disappears (`Style::exit`), relative to its resting look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effect {
    /// Opacity factor the node has at the start of an enter effect or at the
    /// end of an exit effect. It multiplies the node's resting opacity, so
    /// `0.0` is fully transparent.
    pub opacity: f32,
    /// Transform the node has at the start of an enter effect or at the end of
    /// an exit effect, applied on top of its resting transform. For an enter
    /// effect the two combine field by field: offsets and rotations add,
    /// scales multiply.
    pub transform: Transform,
    /// Duration, easing and delay of the move between this state and the
    /// resting look.
    pub transition: Transition,
}

impl Effect {
    /// Fades from or to fully transparent over `milliseconds`, with no
    /// movement.
    #[must_use]
    pub fn fade(milliseconds: u64) -> Self {
        Self {
            opacity: 0.0,
            transform: Transform::IDENTITY,
            transition: Transition::new(milliseconds),
        }
    }
    /// Fades while moving from (or to) an offset.
    #[must_use]
    pub fn slide(x: f32, y: f32, milliseconds: u64) -> Self {
        Self {
            transform: Transform::translate(x, y),
            ..Self::fade(milliseconds)
        }
    }
    /// Fades while scaling from (or to) `factor`.
    #[must_use]
    pub fn zoom(factor: f32, milliseconds: u64) -> Self {
        Self {
            transform: Transform::scale(factor),
            ..Self::fade(milliseconds)
        }
    }
}

/// One stop of a keyframe animation. A property that no stop sets is not
/// overridden. A stop that leaves a property `None` does not pull it back to
/// the node's own value: between that stop and a neighbouring stop that sets it,
/// the neighbour's value is held.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[must_use]
pub struct Keyframe {
    /// Position in 0..=1 within an iteration, after the animation's easing.
    pub at: f32,
    /// Opacity factor at this stop; it multiplies the node's own opacity.
    pub opacity: Option<f32>,
    /// Transform at this stop, combined with the node's own transform: offsets
    /// and rotations add, scales multiply.
    pub transform: Option<Transform>,
    /// Background color at this stop. It replaces the node's own background,
    /// and is blended channel by channel with the colors of the neighbouring
    /// stops.
    pub background: Option<Color>,
    /// Foreground (text and icon) color at this stop. It replaces the node's
    /// own foreground, and is blended like the background.
    pub foreground: Option<Color>,
}

impl Keyframe {
    /// A stop at position `at` (the `at` field) that sets nothing yet; set
    /// properties with the other builder methods.
    pub fn at(at: f32) -> Self {
        Self {
            at,
            ..Self::default()
        }
    }
    /// Sets the opacity at this stop.
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = Some(opacity);
        self
    }
    /// Sets the transform at this stop.
    pub fn transform(mut self, transform: Transform) -> Self {
        self.transform = Some(transform);
        self
    }
    /// Sets the background color at this stop.
    pub fn background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }
    /// Sets the foreground color at this stop.
    pub fn foreground(mut self, color: Color) -> Self {
        self.foreground = Some(color);
        self
    }
}

/// How many times a keyframe [`Animation`] plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Repeat {
    /// Plays one iteration, then holds the last keyframe.
    Once,
    /// Plays the given number of iterations, then holds where the last one
    /// ended: the last keyframe, or the first one when
    /// [`Animation::alternate`] is set and the count is even. A count of zero
    /// plays once.
    Count(u32),
    /// Plays without end. While the node is painted the window keeps
    /// redrawing. Under reduced motion it does not play and shows its last
    /// keyframe, whether or not [`Animation::alternate`] is set.
    Forever,
}

/// A keyframe animation that starts when the node appears (or when the
/// animation value changes) and, when it ends, holds where its last iteration
/// ended (see [`Repeat`]). `Repeat::Forever` keeps the window redrawing while
/// the node is painted. Under reduced motion no animation plays: it shows
/// where it would end, which for `Repeat::Forever` is its last keyframe.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct Animation {
    /// The stops of the animation, sorted by position. [`Animation::new`] sorts
    /// them; a value built by hand must be sorted too.
    pub keyframes: Vec<Keyframe>,
    /// Length of one iteration. A zero duration shows the last keyframe at
    /// once.
    pub duration: Duration,
    /// Timing curve applied to the progress within each iteration, before the
    /// keyframes are looked up. [`Animation::new`] starts with
    /// [`Easing::Linear`].
    pub easing: Easing,
    /// How many iterations to play. [`Animation::new`] starts with
    /// [`Repeat::Once`].
    pub repeat: Repeat,
    /// Play every second iteration backwards.
    pub alternate: bool,
}

impl Animation {
    /// An animation through `keyframes` whose iteration lasts `milliseconds`.
    /// The keyframes are sorted by position; the easing is linear and it plays
    /// once, without alternating.
    pub fn new(keyframes: Vec<Keyframe>, milliseconds: u64) -> Self {
        let mut keyframes = keyframes;
        keyframes.sort_by(|a, b| a.at.total_cmp(&b.at));
        Self {
            keyframes,
            duration: Duration::from_millis(milliseconds),
            easing: Easing::Linear,
            repeat: Repeat::Once,
            alternate: false,
        }
    }
    /// Sets the timing curve applied within each iteration.
    pub fn easing(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }
    /// Sets how many iterations are played.
    pub fn repeat(mut self, repeat: Repeat) -> Self {
        self.repeat = repeat;
        self
    }
    /// Sets whether every second iteration plays backwards.
    pub fn alternate(mut self, alternate: bool) -> Self {
        self.alternate = alternate;
        self
    }
    /// Opacity breathing between 1 and `low`, forever.
    pub fn pulse(low: f32, milliseconds: u64) -> Self {
        Self::new(
            vec![
                Keyframe::at(0.0).opacity(1.0),
                Keyframe::at(1.0).opacity(low),
            ],
            milliseconds,
        )
        .easing(Easing::EaseInOut)
        .repeat(Repeat::Forever)
        .alternate(true)
    }
    /// One clockwise turn per `milliseconds`, forever.
    pub fn spin(milliseconds: u64) -> Self {
        Self::new(
            vec![
                Keyframe::at(0.0).transform(Transform::rotate(0.0)),
                Keyframe::at(1.0).transform(Transform::rotate(360.0)),
            ],
            milliseconds,
        )
        .repeat(Repeat::Forever)
    }

    /// Overrides at `elapsed`, and whether the animation is still running.
    pub(crate) fn sample(&self, elapsed: Duration) -> (Keyframe, bool) {
        let Some(last) = self.keyframes.last() else {
            return (Keyframe::default(), false);
        };
        if self.duration.is_zero() {
            return (*last, false);
        }
        // In f64: an f32 holds no fraction of a cycle after a few days of a
        // short one, and the animation would step instead of move.
        let cycles = elapsed.as_secs_f64() / self.duration.as_secs_f64();
        let limit = self.iterations().map(f64::from);
        if limit.is_some_and(|limit| cycles >= limit) {
            return (self.frozen(), false);
        }
        let iteration = cycles as u64;
        let mut local = (cycles - iteration as f64) as f32;
        if self.alternate && iteration % 2 == 1 {
            local = 1.0 - local;
        }
        (self.at(self.easing.apply(local)), true)
    }

    /// How many iterations it plays, `None` for one without end.
    fn iterations(&self) -> Option<u32> {
        match self.repeat {
            Repeat::Once => Some(1),
            Repeat::Count(count) => Some(count.max(1)),
            Repeat::Forever => None,
        }
    }

    /// Where it holds when it has ended, and what reduced motion shows: the
    /// end of the final iteration, which for one without end is the first.
    pub(crate) fn frozen(&self) -> Keyframe {
        let Some(last) = self.keyframes.last() else {
            return Keyframe::default();
        };
        if self.duration.is_zero() {
            return *last;
        }
        let last_iteration = self.iterations().map_or(0, |count| count - 1);
        let local = if self.alternate && last_iteration % 2 == 1 {
            0.0
        } else {
            1.0
        };
        self.at(self.easing.apply(local))
    }

    fn at(&self, position: f32) -> Keyframe {
        let next = self
            .keyframes
            .iter()
            .position(|frame| frame.at >= position)
            .unwrap_or(self.keyframes.len() - 1);
        let to = self.keyframes[next];
        let from = self.keyframes[next.saturating_sub(1)];
        let span = to.at - from.at;
        let t = if span > 0.0 {
            ((position - from.at) / span).clamp(0.0, 1.0)
        } else {
            1.0
        };
        Keyframe {
            at: position,
            opacity: mix(from.opacity, to.opacity, |a, b| lerp(a, b, t)),
            transform: mix(from.transform, to.transform, |a, b| a.lerp(b, t)),
            background: mix(from.background, to.background, |a, b| lerp_color(a, b, t)),
            foreground: mix(from.foreground, to.foreground, |a, b| lerp_color(a, b, t)),
        }
    }
}

fn mix<T: Copy>(from: Option<T>, to: Option<T>, blend: impl Fn(T, T) -> T) -> Option<T> {
    match (from, to) {
        (Some(from), Some(to)) => Some(blend(from, to)),
        (value, None) | (None, value) => value,
    }
}

pub(crate) fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

#[expect(
    missing_docs,
    reason = "named only by the widgets crate, through `kernel`"
)]
#[must_use]
pub fn lerp_color(from: Color, to: Color, t: f32) -> Color {
    let channel = |a: u8, b: u8| {
        lerp(f32::from(a), f32::from(b), t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color(
        channel(from.0, to.0),
        channel(from.1, to.1),
        channel(from.2, to.2),
        channel(from.3, to.3),
    )
}

/// Everything the engine interpolates for one node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shown {
    pub background: Option<Color>,
    pub foreground: Color,
    pub radius: Corners,
    pub opacity: f32,
    pub transform: Transform,
    /// How far a switch's thumb has travelled from its off position, 0 to 1.
    pub knob: f32,
}

impl Shown {
    pub(crate) fn lerp(self, to: Self, t: f32) -> Self {
        // A missing background fades from or to the other side's transparent twin.
        let clear = |color: Color| Color(color.0, color.1, color.2, 0);
        let background = match (self.background, to.background) {
            (None, None) => None,
            (Some(from), Some(to)) => Some(lerp_color(from, to, t)),
            (None, Some(to)) => Some(lerp_color(clear(to), to, t)),
            (Some(from), None) => Some(lerp_color(from, clear(from), t)),
        };
        Self {
            background,
            foreground: lerp_color(self.foreground, to.foreground, t),
            radius: Corners::new(
                lerp(self.radius.top_left, to.radius.top_left, t),
                lerp(self.radius.top_right, to.radius.top_right, t),
                lerp(self.radius.bottom_right, to.radius.bottom_right, t),
                lerp(self.radius.bottom_left, to.radius.bottom_left, t),
            ),
            opacity: lerp(self.opacity, to.opacity, t),
            transform: self.transform.lerp(to.transform, t),
            knob: lerp(self.knob, to.knob, t),
        }
    }
}

pub(crate) fn lerp_rect(from: Rect, to: Rect, t: f32) -> Rect {
    Rect {
        x: lerp(from.x, to.x, t),
        y: lerp(from.y, to.y, t),
        width: lerp(from.width, to.width, t),
        height: lerp(from.height, to.height, t),
    }
}
