//! Renderer-independent geometry, text measurement, and ordered paint commands.
#![no_std]
#![warn(missing_docs)]
extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

#[cfg(feature = "std")]
#[doc(hidden)]
pub mod filter;
#[cfg(not(feature = "std"))]
mod float;
mod image;
mod path;
mod text;
// Needed where `core` lacks the method (the MSRV); unused where `core` has it.
#[cfg(not(feature = "std"))]
#[allow(
    unused_imports,
    reason = "newer compilers have these float methods in `core`; older ones, down to the MSRV, need the trait"
)]
use float::FloatExt as _;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
pub use image::{Image, ImageFrame, VectorImage};
pub use path::{Brush, Cap, Dash, Fill, FillRule, Join, Path, Segment, Stroke, SvgPathError};
pub use text::{
    Affinity, CaretStop, FontFamily, MonospaceMeasurer, TextAlign, TextCluster, TextGeometry,
    TextLine, TextMeasurer, TextSpan, TextStyle, TextWrap,
};

/// A position in logical pixels, measured from the top left corner of whatever the
/// coordinates are relative to. `x` grows to the right and `y` grows downward.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// Distance from the left, in logical pixels.
    pub x: f32,
    /// Distance from the top, in logical pixels.
    pub y: f32,
}

/// A width and a height in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// Horizontal extent, in logical pixels.
    pub width: f32,
    /// Vertical extent, in logical pixels.
    pub height: f32,
}

impl Size {
    /// A size of `width` by `height` logical pixels. Usable in constants.
    #[must_use]
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

/// A rectangle in logical pixels, given by its top left corner and its extent.
/// It covers `x..x + width` horizontally and `y..y + height` vertically, so the
/// left and top edges are inside it and the right and bottom edges are not.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// Left edge, in logical pixels.
    pub x: f32,
    /// Top edge, in logical pixels.
    pub y: f32,
    /// Horizontal extent, in logical pixels.
    pub width: f32,
    /// Vertical extent, in logical pixels.
    pub height: f32,
}

impl Rect {
    /// The rectangle moved by `offset`, with the same size.
    #[must_use]
    pub fn translated(self, offset: Point) -> Self {
        Self {
            x: self.x + offset.x,
            y: self.y + offset.y,
            ..self
        }
    }

    /// The rectangle `factor` times as large and as far from the origin.
    #[must_use]
    pub fn scaled(self, factor: f32) -> Self {
        Self {
            x: self.x * factor,
            y: self.y * factor,
            width: self.width * factor,
            height: self.height * factor,
        }
    }

    /// The smallest rectangle that contains both. A rectangle with no width or
    /// height still counts by its position, so the union with an empty one can be
    /// larger than the other rectangle.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Self {
            x,
            y,
            width: (self.x + self.width).max(other.x + other.width) - x,
            height: (self.y + self.height).max(other.y + other.height) - y,
        }
    }

    /// Whether `p` is inside the rectangle. The left and top edges are inside, the
    /// right and bottom edges are not, so a rectangle with no width or no height
    /// contains no point.
    #[must_use]
    pub fn contains(self, p: Point) -> bool {
        p.x >= self.x && p.y >= self.y && p.x < self.x + self.width && p.y < self.y + self.height
    }

    /// The area both rectangles cover. When they do not overlap, or only share an
    /// edge, the result has no width, no height, or neither. Its `x` and `y` are
    /// still the larger of the two left edges and the larger of the two top
    /// edges.
    #[must_use]
    pub fn intersect(self, other: Self) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        Self {
            x,
            y,
            width: (self.x + self.width).min(other.x + other.width).max(x) - x,
            height: (self.y + self.height).min(other.y + other.height).max(y) - y,
        }
    }
}

/// A corner radius for each corner of a rectangle, in logical pixels. They run
/// clockwise from the top left, as CSS's `border-radius` gives them, and are
/// physical: the top left stays on the left in a right-to-left window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corners {
    /// Radius of the top left corner, in logical pixels.
    pub top_left: f32,
    /// Radius of the top right corner, in logical pixels.
    pub top_right: f32,
    /// Radius of the bottom right corner, in logical pixels.
    pub bottom_right: f32,
    /// Radius of the bottom left corner, in logical pixels.
    pub bottom_left: f32,
}

impl Corners {
    /// Square on every corner.
    pub const ZERO: Self = Self::all(0.0);

    /// The same radius on every corner.
    #[must_use]
    pub const fn all(radius: f32) -> Self {
        Self::new(radius, radius, radius, radius)
    }

    /// In the order CSS gives them: top left, top right, bottom right, bottom
    /// left.
    #[must_use]
    pub const fn new(top_left: f32, top_right: f32, bottom_right: f32, bottom_left: f32) -> Self {
        Self {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        }
    }

    /// `radius` on the top two corners, square at the bottom: the shape of a
    /// header at the top of a rounded card.
    #[must_use]
    pub const fn top(radius: f32) -> Self {
        Self::new(radius, radius, 0.0, 0.0)
    }

    /// `radius` on the bottom two corners, square at the top.
    #[must_use]
    pub const fn bottom(radius: f32) -> Self {
        Self::new(0.0, 0.0, radius, radius)
    }

    /// The radii a box `width` by `height` can have, as CSS limits them: a
    /// radius of zero or less, or one that is not a number, is zero, and when
    /// two radii along a side add up to more than the side, all four are
    /// scaled down by the same factor until they fit. So on a square the
    /// four radii of one value stop at half the side, which makes a circle.
    /// Then none is more than half the shorter side, so that every corner's
    /// arc stays in its own quarter of the box: where CSS lets one corner
    /// take the whole of a side, this stops it at half.
    #[must_use]
    pub fn limited(self, width: f32, height: f32) -> Self {
        // Far past any box, and short of infinity, which no factor can scale.
        let clean = |radius: f32| if radius > 0.0 { radius.min(1.0e9) } else { 0.0 };
        let (width, height) = (width.max(0.0), height.max(0.0));
        let Self {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        } = self.map(clean);
        if top_left == top_right && top_right == bottom_right && bottom_right == bottom_left {
            return Self::all(top_left.min(width / 2.0).min(height / 2.0));
        }
        let mut scale = 1.0_f32;
        for (side, sum) in [
            (width, top_left + top_right),
            (width, bottom_left + bottom_right),
            (height, top_left + bottom_left),
            (height, top_right + bottom_right),
        ] {
            if sum > side {
                scale = scale.min(side / sum);
            }
        }
        let most = width.min(height) / 2.0;
        Self::new(top_left, top_right, bottom_right, bottom_left)
            .map(|radius| (radius * scale).min(most))
    }

    /// The smallest of the four radii: the one a shape that has a single
    /// radius takes, so that it is round only where all four corners are.
    #[must_use]
    pub fn smallest(self) -> f32 {
        self.top_left
            .min(self.top_right)
            .min(self.bottom_right)
            .min(self.bottom_left)
    }

    /// Each radius through `f`, in the order `new` takes them.
    fn map(self, f: impl Fn(f32) -> f32) -> Self {
        Self::new(
            f(self.top_left),
            f(self.top_right),
            f(self.bottom_right),
            f(self.bottom_left),
        )
    }
}

/// A damaged frame is at most this many regions, so that a renderer does not
/// draw an unbounded number of scissored passes.
const DAMAGE_REGIONS: usize = 8;
/// Damaged rectangles this close, in logical pixels, are one: a second pass
/// over a thin gap costs more than painting the gap.
const DAMAGE_GAP: f32 = 8.0;

/// Adds `rect` to the damaged `regions`. Rectangles that overlap or nearly
/// touch become one, and no more than `DAMAGE_REGIONS` are kept: past that the
/// pair that costs the least extra area is joined. For the kernel and the
/// renderers; not part of the public API.
#[doc(hidden)]
pub fn add_damage(regions: &mut Vec<Rect>, mut rect: Rect) {
    if !(rect.width > 0.0 && rect.height > 0.0) {
        return;
    }
    let near = |a: Rect, b: Rect| {
        a.x - DAMAGE_GAP <= b.x + b.width
            && b.x - DAMAGE_GAP <= a.x + a.width
            && a.y - DAMAGE_GAP <= b.y + b.height
            && b.y - DAMAGE_GAP <= a.y + a.height
    };
    let area = |rect: Rect| rect.width * rect.height;
    loop {
        while let Some(at) = regions.iter().position(|region| near(*region, rect)) {
            rect = rect.union(regions.swap_remove(at));
        }
        regions.push(rect);
        if regions.len() <= DAMAGE_REGIONS {
            return;
        }
        let waste = |a: usize, b: usize| {
            area(regions[a].union(regions[b])) - area(regions[a]) - area(regions[b])
        };
        let (a, b) = (0..regions.len())
            .flat_map(|a| (a + 1..regions.len()).map(move |b| (a, b)))
            .min_by(|x, y| waste(x.0, x.1).total_cmp(&waste(y.0, y.1)))
            .unwrap();
        // The join is added like any damage: it can reach further regions.
        rect = regions.swap_remove(b).union(regions.swap_remove(a));
    }
}

/// The pixels of a surface that `rect` touches: x, y, width and height. The
/// surface has its corner at `origin` in logical pixels, `scale` physical
/// pixels to a logical one and `size` in pixels. The rectangle is rounded
/// outward and kept inside the surface; one with no area touches nothing. For
/// the renderers, which clip and scissor by it alike; not part of the public
/// API.
#[doc(hidden)]
#[must_use]
pub fn pixel_rect(rect: Rect, origin: [f32; 2], scale: f32, size: [u32; 2]) -> [u32; 4] {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return [0; 4];
    }
    let edge = |value: f32, axis: usize, up: bool| {
        let pixel = (value - origin[axis]) * scale;
        let pixel = if up { pixel.ceil() } else { pixel.floor() };
        pixel.max(0.0).min(size[axis] as f32) as u32
    };
    let (x, y) = (edge(rect.x, 0, false), edge(rect.y, 1, false));
    let right = edge(rect.x + rect.width, 0, true);
    let bottom = edge(rect.y + rect.height, 1, true);
    [x, y, right.saturating_sub(x), bottom.saturating_sub(y)]
}

/// sRGB color, with straight alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8, pub u8);

impl Color {
    /// Fully transparent black, `(0, 0, 0, 0)`.
    pub const TRANSPARENT: Self = Self(0, 0, 0, 0);
    /// Opaque white, `(255, 255, 255, 255)`.
    pub const WHITE: Self = Self(255, 255, 255, 255);

    /// An opaque colour from its red, green and blue channels, each `0..=255`.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self(r, g, b, 255)
    }

    /// `#rrggbb`, or `#rrggbbaa` when not opaque. For the framework's own
    /// tools; not part of the public API.
    #[doc(hidden)]
    #[must_use]
    pub fn hex(self) -> String {
        let Self(r, g, b, a) = self;
        if a == 255 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        }
    }

    /// The colour as four floats for blending in linear light: red, green and blue
    /// decoded from the sRGB encoding to linear values in `0.0..=1.0`, and alpha
    /// as `alpha / 255` with no transfer curve applied. The result is not
    /// premultiplied.
    #[must_use]
    pub fn linear(self) -> [f32; 4] {
        let convert = |c: u8| {
            let c = f32::from(c) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        [
            convert(self.0),
            convert(self.1),
            convert(self.2),
            f32::from(self.3) / 255.0,
        ]
    }

    /// How bright the colour looks, as WCAG 2 defines relative luminance:
    /// `0.0` for black and `1.0` for white. Alpha is ignored.
    #[must_use]
    pub fn relative_luminance(self) -> f32 {
        let [r, g, b, _] = self.linear();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// The WCAG 2 contrast ratio of two colours, in either order: from `1.0`
    /// for the same colour to `21.0` for black on white. Text needs at least
    /// 4.5 against its background (3.0 when large), and the parts of a control
    /// that show its state need 3.0. Alpha is ignored, so blend a translucent
    /// colour over what is under it first.
    #[must_use]
    pub fn contrast_ratio(self, other: Color) -> f32 {
        let (a, b) = (self.relative_luminance(), other.relative_luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

/// A 2×3 affine transform in absolute logical pixels:
/// `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    /// Horizontal scale; the multiplier of `x` in the new `x`.
    pub a: f32,
    /// How much `x` adds to the new `y`: a shear, or the sine of a rotation.
    pub b: f32,
    /// How much `y` adds to the new `x`: a shear, or the negative sine of a rotation.
    pub c: f32,
    /// Vertical scale; the multiplier of `y` in the new `y`.
    pub d: f32,
    /// Horizontal translation, in logical pixels, added to the new `x`.
    pub e: f32,
    /// Vertical translation, in logical pixels, added to the new `y`.
    pub f: f32,
}

impl Default for Affine {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Affine {
    /// The transform that changes nothing.
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    /// A move by `x` to the right and `y` down, in logical pixels.
    #[must_use]
    pub fn translate(x: f32, y: f32) -> Self {
        Self {
            e: x,
            f: y,
            ..Self::IDENTITY
        }
    }

    /// A scale by `x` horizontally and `y` vertically, about the origin. Negative
    /// values mirror.
    #[must_use]
    pub fn scale(x: f32, y: f32) -> Self {
        Self {
            a: x,
            d: y,
            ..Self::IDENTITY
        }
    }

    /// Clockwise rotation in degrees (y grows downward).
    #[must_use]
    pub fn rotate(degrees: f32) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e: 0.0,
            f: 0.0,
        }
    }

    /// `self` applied first, then `next`.
    #[must_use]
    pub fn then(self, next: Self) -> Self {
        Self {
            a: next.a * self.a + next.c * self.b,
            b: next.b * self.a + next.d * self.b,
            c: next.a * self.c + next.c * self.d,
            d: next.b * self.c + next.d * self.d,
            e: next.a * self.e + next.c * self.f + next.e,
            f: next.b * self.e + next.d * self.f + next.f,
        }
    }

    /// The same transform applied around `pivot` instead of the origin.
    #[must_use]
    pub fn about(self, pivot: Point) -> Self {
        Self::translate(-pivot.x, -pivot.y)
            .then(self)
            .then(Self::translate(pivot.x, pivot.y))
    }

    /// The point after the transform.
    #[must_use]
    pub fn apply(self, point: Point) -> Point {
        Point {
            x: self.a * point.x + self.c * point.y + self.e,
            y: self.b * point.x + self.d * point.y + self.f,
        }
    }

    /// Whether the transform changes nothing, within a tolerance of `1e-5` on each
    /// coefficient.
    #[must_use]
    pub fn is_identity(self) -> bool {
        const EPSILON: f32 = 1e-5;
        (self.a - 1.0).abs() < EPSILON
            && self.b.abs() < EPSILON
            && self.c.abs() < EPSILON
            && (self.d - 1.0).abs() < EPSILON
            && self.e.abs() < EPSILON
            && self.f.abs() < EPSILON
    }
}

/// One command of a scene's display list. Primitives are drawn in order, later
/// ones over earlier ones; see `docs/renderers.md` for what a renderer must do
/// with each. Coordinates are logical pixels and colours are straight sRGB.
/// The enum is non-exhaustive, so a renderer needs a fallback arm. The
/// `glassmere-embedded` renderer draws a subset of what is described here; its
/// crate documentation lists what it leaves out.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Primitive {
    /// A rounded rectangle in one colour. A `radius` is limited to half the shorter
    /// side of `rect`, which on a square makes a circle.
    Quad {
        /// The area to fill, in logical pixels.
        rect: Rect,
        /// The fill colour.
        color: Color,
        /// Corner radius in logical pixels. Zero or less gives square corners.
        radius: f32,
    },
    /// A rectangle in one colour with a radius of its own at each corner. The
    /// radii are limited as [`Corners::limited`] says, and the edges are drawn
    /// as a `Quad`'s are, so four equal radii look as they do there. The core
    /// emits a `Quad` when the four corners are equal and this only when they
    /// differ, so a renderer that does not know it still draws every scene
    /// whose corners are all alike.
    RoundedQuad {
        /// The area to fill, in logical pixels.
        rect: Rect,
        /// The fill colour.
        color: Color,
        /// The radius of each corner, in logical pixels.
        corners: Corners,
    },
    /// A block of text in the default `TextStyle` apart from its size: sans-serif,
    /// weight 400, upright, not wrapped. Lines break at `\n`.
    Text {
        /// Where the block is placed, in logical pixels.
        rect: Rect,
        /// The text to draw.
        text: String,
        /// Font size in logical pixels.
        font_size: f32,
        /// The text colour.
        color: Color,
    },
    /// A block of text in a given style. The text wraps at `rect.width` when
    /// `style.wrap` asks for it, and is not wrapped to any width otherwise.
    StyledText {
        /// Where the block is placed, in logical pixels. Its width is the width that
        /// wrapped text breaks at.
        rect: Rect,
        /// The text to draw.
        text: String,
        /// Font, size, wrapping, direction and spacing of the block.
        style: TextStyle,
        /// The text colour.
        color: Color,
    },
    /// One shaped block of differently styled runs. `style` gives the font
    /// size, wrapping and the defaults spans fall back to, `color` the default
    /// colour. Lines break at `\n` and, when wrapping, at `rect.width`.
    RichText {
        /// Where the block is placed, in logical pixels. Its width is the width that
        /// wrapped text breaks at.
        rect: Rect,
        /// The runs of text, in order. Their texts are concatenated to make the block.
        spans: Vec<TextSpan>,
        /// Font size, wrapping, direction and spacing of the block, and the font
        /// properties that spans leave unset.
        style: TextStyle,
        /// The colour of spans that set none.
        color: Color,
    },
    /// Draws the `source` part of an image into `rect`, scaled with linear
    /// filtering by the CPU and wgpu renderers. `source` is in the image's own
    /// units (pixels of a raster image, natural-size units of a vector image);
    /// fit modes and nine-slice are expressed by the caller through `rect` and
    /// `source`. `tint` replaces the image's colour with its own and multiplies
    /// the image's alpha by the tint's alpha, for single-colour icons. `radius`
    /// rounds the corners of `rect`. A vector image is rasterized whole, at the
    /// size in device pixels that makes `source` fill `rect`.
    Image {
        /// Where the image is drawn, in logical pixels.
        rect: Rect,
        /// The image to draw.
        image: Image,
        /// The part of the image to draw, in the image's own units. Use the whole
        /// image to draw all of it.
        source: Rect,
        /// A colour that replaces the image's own; the image's alpha is multiplied by
        /// the alpha of this colour. `None` draws the image as it is.
        tint: Option<Color>,
        /// Corner radius of `rect`, in logical pixels.
        radius: f32,
    },
    /// Starts a rectangular clip. Nothing is drawn outside the rectangle, which is
    /// intersected (as by `Rect::intersect`) with the clip already active, until
    /// the matching `PopClip`. Clips nest and must be balanced.
    PushClip(Rect),
    /// Ends the clip started by the latest unmatched `PushClip`.
    PopClip,
    /// Starts a group. Everything up to the matching `PopLayer` is rendered as
    /// one image covering `bounds` (content outside is clipped), then composited
    /// into the parent with `opacity` applied to the whole group and `transform`
    /// applied to its pixels in absolute logical coordinates. The clip active at
    /// the push bounds the composited result; clips inside apply to the group's
    /// untransformed content. Layers nest. An `opacity` above `1.0` counts as `1.0`,
    /// and one of `0.0` or less draws nothing. Renderers may draw a layer with
    /// full opacity and an identity transform inline.
    PushLayer {
        /// The area the group covers, in logical pixels.
        bounds: Rect,
        /// Opacity of the whole group, `0.0` for invisible to `1.0` for opaque. Values
        /// above `1.0` count as `1.0`.
        opacity: f32,
        /// Transform of the group's pixels, in absolute logical coordinates.
        transform: Affine,
    },
    /// A rounded rectangle filled with a ramp of colours. `from` and `to` are
    /// in the rectangle's own units, where (0, 0) is its top left corner and
    /// (1, 1) its bottom right one. A linear ramp runs from one to the other;
    /// a radial one runs outward from `from` to the distance of `to`.
    Gradient {
        /// The area to fill, in logical pixels.
        rect: Rect,
        /// Corner radius in logical pixels.
        radius: f32,
        /// Where the ramp starts, in the rectangle's own units: (0, 0) is its top left
        /// corner and (1, 1) its bottom right one.
        from: Point,
        /// Where the ramp ends, in the same units as `from`.
        to: Point,
        /// Sorted by position, which runs from 0 to 1. Fewer than two stops
        /// draws nothing, and a renderer keeps the first eight.
        stops: Vec<GradientStop>,
        /// Whether the ramp is radial, centred on `from`, rather than linear.
        radial: bool,
    },
    /// A blurred rounded rectangle, drawn at its place in the list. `blur` is
    /// the standard deviation of a Gaussian in logical pixels. The shape that
    /// is blurred is `rect` grown by `spread` on every side and moved by
    /// `offset`. An outer shadow is that shape, so it also covers the area
    /// under `rect` itself. An `inset` shadow is what that shape does not
    /// cover, kept inside the unmoved `rect`: a negative `spread` leaves a wider
    /// frame of shadow, a positive one a narrower frame or none, and `offset`
    /// moves the shape under `rect`, not `rect`. A spread that shrinks the shape
    /// away leaves nothing to blur: an outer shadow draws nothing and an inset
    /// one darkens all of `rect`. The CPU, wgpu and embedded renderers draw it
    /// so.
    Shadow {
        /// The rectangle the shadow is cast from, in logical pixels, before `spread`
        /// and `offset` are applied.
        rect: Rect,
        /// Corner radius of the rectangle, in logical pixels.
        radius: f32,
        /// The shadow colour.
        color: Color,
        /// Standard deviation of the Gaussian blur, in logical pixels.
        blur: f32,
        /// How far the rectangle is grown before blurring, in logical pixels.
        spread: f32,
        /// How far the shadow is moved from `rect`, in logical pixels.
        offset: Point,
        /// Whether the shadow falls inside the rectangle rather than outside it.
        inset: bool,
    },
    /// Whatever the application draws itself. The wgpu renderer runs the drawing
    /// registered for `id` with `Renderer::set_custom_draw`; the CPU and
    /// embedded renderers draw nothing for it.
    Custom {
        /// The area handed to the application's drawing, in logical pixels.
        rect: Rect,
        /// Identifies which of the application's drawing routines draws here.
        id: u64,
    },
    /// Ends the group started by the latest unmatched `PushLayer` and composites it
    /// into its parent.
    PopLayer,
    /// A shape filled, outlined, or both; the outline is drawn over the fill.
    /// The fill says how the inside is found and painted, the stroke how the
    /// outline is joined, capped and dashed.
    Path {
        /// The shape to draw.
        path: Path,
        /// How the inside of the path is found and painted. `None` draws no fill.
        fill: Option<Fill>,
        /// How the outline is drawn. `None` draws no outline.
        stroke: Option<Stroke>,
    },
}

/// One colour of a gradient, and where it sits along it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientStop {
    /// 0 at the start of the ramp, 1 at its end.
    pub at: f32,
    /// The colour of the stop.
    pub color: Color,
}

/// The most stops a renderer keeps of one gradient: the first eight, as the
/// GPU's shader holds a fixed number of them. The CPU, GPU and embedded
/// renderers all drop the rest.
pub const MAX_GRADIENT_STOPS: usize = 8;

impl Primitive {
    /// A copy moved by `offset`. A layer's transform is adjusted so that its content
    /// moves by the same amount.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one flat match, an arm for each primitive"
    )]
    pub fn translated(&self, offset: Point) -> Self {
        match self {
            Self::Quad {
                rect,
                color,
                radius,
            } => Self::Quad {
                rect: rect.translated(offset),
                color: *color,
                radius: *radius,
            },
            Self::RoundedQuad {
                rect,
                color,
                corners,
            } => Self::RoundedQuad {
                rect: rect.translated(offset),
                color: *color,
                corners: *corners,
            },
            Self::Text {
                rect,
                text,
                font_size,
                color,
            } => Self::Text {
                rect: rect.translated(offset),
                text: text.clone(),
                font_size: *font_size,
                color: *color,
            },
            Self::PushClip(rect) => Self::PushClip(rect.translated(offset)),
            Self::StyledText {
                rect,
                text,
                style,
                color,
            } => Self::StyledText {
                rect: rect.translated(offset),
                text: text.clone(),
                style: style.clone(),
                color: *color,
            },
            Self::RichText {
                rect,
                spans,
                style,
                color,
            } => Self::RichText {
                rect: rect.translated(offset),
                spans: spans.clone(),
                style: style.clone(),
                color: *color,
            },
            Self::Image {
                rect,
                image,
                source,
                tint,
                radius,
            } => Self::Image {
                rect: rect.translated(offset),
                image: image.clone(),
                source: *source,
                tint: *tint,
                radius: *radius,
            },
            Self::PopClip => Self::PopClip,
            // Coordinates are absolute, so moving a layer conjugates its transform.
            Self::PushLayer {
                bounds,
                opacity,
                transform,
            } => Self::PushLayer {
                bounds: bounds.translated(offset),
                opacity: *opacity,
                transform: Affine::translate(-offset.x, -offset.y)
                    .then(*transform)
                    .then(Affine::translate(offset.x, offset.y)),
            },
            Self::Gradient {
                rect,
                radius,
                from,
                to,
                stops,
                radial,
            } => Self::Gradient {
                rect: rect.translated(offset),
                radius: *radius,
                from: *from,
                to: *to,
                stops: stops.clone(),
                radial: *radial,
            },
            Self::Shadow {
                rect,
                radius,
                color,
                blur,
                spread,
                offset: shadow,
                inset,
            } => Self::Shadow {
                rect: rect.translated(offset),
                radius: *radius,
                color: *color,
                blur: *blur,
                spread: *spread,
                offset: *shadow,
                inset: *inset,
            },
            Self::Custom { rect, id } => Self::Custom {
                rect: rect.translated(offset),
                id: *id,
            },
            Self::PopLayer => Self::PopLayer,
            Self::Path { path, fill, stroke } => Self::Path {
                path: path.translated(offset),
                fill: fill.clone(),
                stroke: stroke.clone(),
            },
        }
    }

    /// The primitive `factor` times as large, about the origin: its place and
    /// size, and every length in it, such as a font size, a radius and the
    /// width of a stroke. Text and vector images are rasterized at the size
    /// they end up at, which a layer with a scaling transform does not do.
    #[must_use]
    pub fn scaled(&self, factor: f32) -> Self {
        let mut scaled = self.clone();
        match &mut scaled {
            Self::Quad { rect, radius, .. }
            | Self::Image { rect, radius, .. }
            | Self::Gradient { rect, radius, .. } => {
                *rect = rect.scaled(factor);
                *radius *= factor;
            }
            Self::RoundedQuad { rect, corners, .. } => {
                *rect = rect.scaled(factor);
                *corners = corners.map(|radius| radius * factor);
            }
            Self::Text {
                rect, font_size, ..
            } => {
                *rect = rect.scaled(factor);
                *font_size *= factor;
            }
            Self::StyledText { rect, style, .. } | Self::RichText { rect, style, .. } => {
                *rect = rect.scaled(factor);
                style.font_size *= factor;
                style.letter_spacing *= factor;
            }
            Self::PushClip(rect) | Self::Custom { rect, .. } => *rect = rect.scaled(factor),
            Self::PushLayer {
                bounds, transform, ..
            } => {
                *bounds = bounds.scaled(factor);
                transform.e *= factor;
                transform.f *= factor;
            }
            Self::Shadow {
                rect,
                radius,
                blur,
                spread,
                offset,
                ..
            } => {
                *rect = rect.scaled(factor);
                *radius *= factor;
                *blur *= factor;
                *spread *= factor;
                offset.x *= factor;
                offset.y *= factor;
            }
            Self::Path { path, stroke, .. } => {
                *path = path.scaled(factor);
                if let Some(stroke) = stroke {
                    stroke.width *= factor;
                    if let Some(dash) = &mut stroke.dash {
                        dash.offset *= factor;
                        dash.lengths.iter_mut().for_each(|length| *length *= factor);
                    }
                }
            }
            Self::PopClip | Self::PopLayer => {}
        }
        scaled
    }
}

/// A frame's display list: the size of the surface in logical pixels and the
/// primitives to draw on it, in order. This is what a renderer is given.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    /// The size of the surface in logical pixels. The CPU and wgpu renderers are
    /// given the size in device pixels and the scale factor as arguments, and
    /// multiply every coordinate of the scene by the factor.
    pub size: Size,
    /// What to draw, in drawing order.
    pub primitives: Vec<Primitive>,
}
