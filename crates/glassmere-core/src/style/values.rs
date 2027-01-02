//! The paint and decoration values a `Style` takes: state paint, cursors,
//! edges, text decoration and overflow, focus rings, gradients and shadows.

use super::*;

/// Paint properties a pseudo-state may override. Layout never changes with state,
/// so state transitions stay repaint-only.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Paint {
    /// Replaces the background colour while the state is active; `None` keeps
    /// it.
    pub background: Option<Color>,
    /// Replaces the foreground (text) colour while the state is active; `None`
    /// keeps it.
    pub foreground: Option<Color>,
    /// Replaces the corner radius, in logical pixels, while the state is
    /// active; `None` keeps it.
    pub radius: Option<f32>,
    /// Replaces the group opacity, 0..=1, while the state is active; `None`
    /// keeps it. It replaces the node's opacity and is not multiplied with it.
    pub opacity: Option<f32>,
    /// Replaces the visual transform while the state is active; `None` keeps
    /// it.
    pub transform: Option<Transform>,
}

impl Paint {
    /// A `Paint` that overrides only the opacity, 0..=1.
    #[must_use]
    pub fn opacity(opacity: f32) -> Self {
        Self {
            opacity: Some(opacity),
            ..Self::default()
        }
    }
    /// A `Paint` that overrides only the transform.
    #[must_use]
    pub fn transform(transform: Transform) -> Self {
        Self {
            transform: Some(transform),
            ..Self::default()
        }
    }
    /// A `Paint` that overrides only the background colour.
    #[must_use]
    pub fn background(color: Color) -> Self {
        Self {
            background: Some(color),
            ..Self::default()
        }
    }
    /// A `Paint` that overrides only the foreground colour.
    #[must_use]
    pub fn foreground(color: Color) -> Self {
        Self {
            foreground: Some(color),
            ..Self::default()
        }
    }
}

/// The shape of the pointer over a node, as `Style::cursor` sets it and
/// `Context::cursor` reports it for a host to show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cursor {
    /// The arrow.
    #[default]
    Default,
    /// The hand over something that can be pressed.
    Pointer,
    /// The I-beam over text.
    Text,
    /// A crosshair.
    Crosshair,
    /// Four arrows: something that can be moved.
    Move,
    /// An open hand: something that can be grabbed and dragged.
    Grab,
    /// A closed hand: something being dragged.
    Grabbing,
    /// A pointer that says the action is not available here.
    NotAllowed,
    /// A pointer with a question mark: help is available.
    Help,
    /// A pointer that says the program is busy.
    Wait,
    /// Left and right edges, as over a column divider.
    ColResize,
    /// Top and bottom edges, as over a row divider.
    RowResize,
}

/// Which sides of a box have an automatic margin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutoEdges {
    /// Whether the top margin is automatic.
    pub top: bool,
    /// Whether the right margin is automatic.
    pub right: bool,
    /// Whether the bottom margin is automatic.
    pub bottom: bool,
    /// Whether the left margin is automatic.
    pub left: bool,
}

impl AutoEdges {
    /// No side is automatic.
    pub const NONE: Self = Self {
        top: false,
        right: false,
        bottom: false,
        left: false,
    };
    /// Left and right.
    pub const HORIZONTAL: Self = Self {
        top: false,
        right: true,
        bottom: false,
        left: true,
    };
    /// Top and bottom.
    pub const VERTICAL: Self = Self {
        top: true,
        right: false,
        bottom: true,
        left: false,
    };
    /// Every side is automatic.
    pub const ALL: Self = Self {
        top: true,
        right: true,
        bottom: true,
        left: true,
    };
}

/// A length in logical pixels for each side of a box, as `margin`,
/// `padding_sides` and `border_sides` take.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    /// The length on the top side, in logical pixels.
    pub top: f32,
    /// The length on the right side, in logical pixels.
    pub right: f32,
    /// The length on the bottom side, in logical pixels.
    pub bottom: f32,
    /// The length on the left side, in logical pixels.
    pub left: f32,
}

impl Edges {
    /// Zero on every side.
    pub const ZERO: Self = Self::all(0.0);

    /// The same on every side.
    #[must_use]
    pub const fn all(value: f32) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    /// `horizontal` on the left and right, `vertical` on the top and bottom.
    #[must_use]
    pub const fn xy(horizontal: f32, vertical: f32) -> Self {
        Self {
            top: vertical,
            right: horizontal,
            bottom: vertical,
            left: horizontal,
        }
    }

    /// In the order CSS gives them: top, right, bottom, left.
    #[must_use]
    pub const fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }
}

/// A rule drawn on a line of text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextDecoration {
    /// No rule. The default.
    #[default]
    None,
    /// Under the text.
    Underline,
    /// Through the middle of the text.
    LineThrough,
}

/// Which end of a line that does not fit gives way to `…`. See
/// [`Label::cut`](crate::Label::cut) and [`Ui::cut_text`](crate::Ui::cut_text).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TextCut {
    /// The end is cut off: `The quick brown…`. The default.
    #[default]
    End,
    /// The start is cut off, as a file path wants: `…/src/main.rs`. In
    /// right-to-left text this is the logical start of the string.
    Start,
}

/// What a line of text that is wider than its box shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextOverflow {
    /// Cut at the edge of the box.
    Clip,
    /// Ended with an ellipsis, `…`, where the next character would not fit. The default.
    #[default]
    Ellipsis,
}

/// The outline a node draws while it has keyboard focus. It is a stroked
/// rounded rectangle that follows the node's radius and lies inside the
/// node's box, so it is painted and repainted with the node. It is drawn over
/// the node's content and children; on a custom widget a line one pixel wide
/// in the theme's `window` colour runs along its inner edge.
///
/// By default a node shows it after keyboard navigation and not after a
/// click, as a browser does, except in widgets that take typed text, which
/// always show it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct FocusRing {
    /// Stroke width in logical pixels. Zero or less draws no ring.
    pub width: f32,
    /// The ring's colour; `None` takes the theme's `focus` colour.
    pub color: Option<Color>,
    /// How far the ring sits in from the inside of the node's border, or from
    /// the node's edge when it has none, in logical pixels. A negative inset is
    /// taken as 0.
    pub inset: f32,
}

impl FocusRing {
    /// No ring at all.
    pub const NONE: Self = Self {
        width: 0.0,
        color: None,
        inset: 0.0,
    };

    /// The theme's colour, `width` thick, with no inset.
    pub const fn new(width: f32) -> Self {
        Self {
            width,
            color: None,
            inset: 0.0,
        }
    }

    /// Sets the ring's colour instead of the theme's `focus` colour.
    pub const fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Sets how far the ring sits in from the inside of the node's border, in
    /// logical pixels; see [`FocusRing::inset`](field@FocusRing::inset).
    pub const fn inset(mut self, inset: f32) -> Self {
        self.inset = inset;
        self
    }
}

/// A ramp of colours filling a node. `from` and `to` are in the node's own
/// units, where (0, 0) is its top left corner and (1, 1) its bottom right.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct Gradient {
    /// Where the ramp starts, in the node's own units: (0, 0) is its top left
    /// corner and (1, 1) its bottom right. For a radial gradient, the centre.
    pub from: (f32, f32),
    /// Where the ramp ends, in the node's own units. For a radial gradient, a
    /// point on the outer edge of the ramp.
    pub to: (f32, f32),
    /// At least two; fewer draws nothing. A renderer keeps the first eight.
    pub stops: Vec<glassmere_scene::GradientStop>,
    /// A ramp outward from `from` rather than along the line to `to`.
    pub radial: bool,
}

impl Gradient {
    /// Top to bottom.
    pub fn down(from: Color, to: Color) -> Self {
        Self::linear((0.0, 0.0), (0.0, 1.0), from, to)
    }

    /// A linear ramp from `start` at the point `from` to `end` at the point
    /// `to`, both in the node's own units (0 to 1 across the box).
    pub fn linear(from: (f32, f32), to: (f32, f32), start: Color, end: Color) -> Self {
        Self {
            from,
            to,
            stops: vec![
                glassmere_scene::GradientStop {
                    at: 0.0,
                    color: start,
                },
                glassmere_scene::GradientStop {
                    at: 1.0,
                    color: end,
                },
            ],
            radial: false,
        }
    }

    /// Outward from the middle to the edge.
    pub fn radial(centre: Color, edge: Color) -> Self {
        Self {
            radial: true,
            ..Self::linear((0.5, 0.5), (1.0, 0.5), centre, edge)
        }
    }

    /// Replaces the colour stops, each with a position from 0 (the start of the
    /// ramp) to 1 (its end).
    pub fn stops(mut self, stops: Vec<glassmere_scene::GradientStop>) -> Self {
        self.stops = stops;
        self
    }
}

/// How what a container scrolls goes away at its edges; see
/// [`Style::scroll_fade`](crate::Style::scroll_fade).
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct ScrollFade {
    /// The colour the content fades into: that of the container, or of what is
    /// behind it when it has none.
    pub color: Color,
    /// How far from the edge the fade starts, in logical pixels, and at most
    /// half of the container.
    pub length: f32,
}

impl ScrollFade {
    /// A fade into `color` over the last `length` logical pixels.
    pub const fn new(color: Color, length: f32) -> Self {
        Self { color, length }
    }

    /// Its length in a container with a side of `room`.
    pub(crate) fn within(self, room: f32) -> f32 {
        super::engine::Finite::finite(self.length)
            .min(room / 2.0)
            .max(0.0)
    }

    /// The ramp to the edge, `shown` of it: gentle at both ends, so that
    /// neither shows as a line.
    pub(crate) fn stops(self, shown: f32) -> Vec<glassmere_scene::GradientStop> {
        const LAST: usize = glassmere_scene::MAX_GRADIENT_STOPS - 1;
        let Color(red, green, blue, alpha) = self.color;
        let stops = (0..=LAST).map(|step| {
            let at = step as f32 / LAST as f32;
            let eased = at * at * (3.0 - 2.0 * at);
            let alpha = f32::from(alpha) * eased * shown + 0.5;
            glassmere_scene::GradientStop {
                at,
                color: Color(red, green, blue, alpha as u8),
            }
        });
        stops.collect()
    }
}

/// A blurred rounded rectangle behind a node, or inside its edges.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct Shadow {
    /// The colour of the shadow, with its own alpha.
    pub color: Color,
    /// Standard deviation of the blur, in logical pixels.
    pub blur: f32,
    /// Grows the rectangle before blurring it.
    pub spread: f32,
    /// How far the shadow is moved from the node, `(x, y)` in logical pixels.
    /// Positive `y` is down.
    pub offset: (f32, f32),
    /// Draws the shadow inside the node's edges instead of behind it. `spread`
    /// and `offset` are meant for a shadow behind the node: the CPU and GPU
    /// renderers do not treat them alike on an inset one.
    pub inset: bool,
}

impl Shadow {
    /// A shadow of `color` blurred by `blur`, directly behind the node: no
    /// offset, no spread.
    pub fn new(color: Color, blur: f32) -> Self {
        Self {
            color,
            blur,
            spread: 0.0,
            offset: (0.0, 0.0),
            inset: false,
        }
    }

    /// The usual lift: down a little, blurred, behind the node.
    pub fn lift(color: Color, blur: f32, down: f32) -> Self {
        Self {
            offset: (0.0, down),
            ..Self::new(color, blur)
        }
    }

    /// Sets how much the rectangle grows (negative: shrinks) before it is
    /// blurred, in logical pixels.
    pub fn spread(mut self, spread: f32) -> Self {
        self.spread = spread;
        self
    }

    /// Draws the shadow inside the node's edges instead of behind it.
    pub fn inset(mut self) -> Self {
        self.inset = true;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::TextOverflow;
    use crate::Style;

    #[test]
    fn text_overflow_default_is_ellipsis_like_style() {
        assert_eq!(TextOverflow::default(), TextOverflow::Ellipsis);
        assert_eq!(TextOverflow::default(), Style::default().text_overflow);
    }
}
