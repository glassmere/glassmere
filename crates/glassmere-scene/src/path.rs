//! Shapes of straight and curved segments.

use crate::{Color, Corners, GradientStop, Point, Rect};
use alloc::vec::Vec;

mod svg;
pub use svg::SvgPathError;

/// A shape of straight and curved segments, in the same logical coordinates
/// as the rest of the scene. Each `move_to` starts a subpath; `close` joins a
/// subpath back to where it started. A fill says by `FillRule` which points
/// are inside: by the non-zero rule a subpath wound the other way inside
/// another cuts a hole.
///
/// ```
/// use glassmere_scene::{Path, Point};
///
/// let mut triangle = Path::new();
/// triangle
///     .move_to(Point { x: 0.0, y: 0.0 })
///     .line_to(Point { x: 10.0, y: 0.0 })
///     .line_to(Point { x: 5.0, y: 8.0 })
///     .close();
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    segments: Vec<Segment>,
}

/// One step of a [`Path`], as [`Path::segments`] reports it. Curves and lines
/// start where the previous segment ended.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Segment {
    /// Starts a new subpath at this point, without drawing to it.
    Move(Point),
    /// A straight line from the current point to this one.
    Line(Point),
    /// A quadratic curve: its control point, then where it ends.
    Quad(Point, Point),
    /// A cubic curve: its two control points, then where it ends.
    Cubic(Point, Point, Point),
    /// A straight edge back to where the subpath started, which ends it. The
    /// stroke joins the two ends instead of capping them.
    Close,
}

/// How a stroke turns a corner. Where a curve turns back on itself there is
/// none: the stroke is round there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Join {
    /// The outer edges run on to meet in a point, unless the corner is longer
    /// than `Stroke::miter_limit` allows, measured as described there: then it
    /// is bevelled.
    #[default]
    Miter,
    /// A circular arc around the corner.
    Round,
    /// The outer corners are joined by a straight edge.
    Bevel,
}

/// How a stroke ends, at the ends of an open subpath and of each dash.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Cap {
    /// Cut square at the end point.
    #[default]
    Butt,
    /// A half circle around the end point.
    Round,
    /// Cut square, half a width past the end point.
    Square,
}

/// Which points a fill covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum FillRule {
    /// A point is inside when the subpaths wind around it a net number of
    /// times: one wound the other way inside another cuts a hole.
    #[default]
    NonZero,
    /// A point is inside when a ray from it crosses an odd number of edges,
    /// whichever way they run.
    EvenOdd,
}

/// What a fill is painted with. A ramp needs at least two stops, and a
/// renderer keeps the first eight: with fewer than two the CPU and wgpu
/// renderers draw nothing, and the embedded renderer paints a ramp as one
/// colour, that of its first stop.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Brush {
    /// One colour.
    Solid(Color),
    /// A ramp from `from` to `to`. Both are in the path's own units, where
    /// (0, 0) is the top left corner of `Path::bounds` and (1, 1) the bottom
    /// right one, as in `Primitive::Gradient`; so are the units of a radial
    /// ramp, which is an ellipse where the bounds are not square.
    Linear {
        /// Where the ramp starts, in the path's own units.
        from: Point,
        /// Where the ramp ends, in the path's own units.
        to: Point,
        /// Sorted by position, which runs from 0 to 1.
        stops: Vec<GradientStop>,
    },
    /// A ramp running outward from `from` to the distance of `to`, in the
    /// same units.
    Radial {
        /// The centre of the ramp, in the path's own units.
        from: Point,
        /// A point at the radius of the ramp: the ramp reaches its last stop at
        /// the distance of `to` from `from`.
        to: Point,
        /// Sorted by position, which runs from 0 to 1.
        stops: Vec<GradientStop>,
    },
}

/// The inside of a path, and how it is painted.
#[derive(Clone, Debug, PartialEq)]
pub struct Fill {
    /// What paints the inside.
    pub brush: Brush,
    /// How the inside is found: which points the subpaths enclose.
    pub rule: FillRule,
}

/// Opaque black, by the non-zero rule.
impl Default for Fill {
    fn default() -> Self {
        Color(0, 0, 0, 255).into()
    }
}

impl From<Color> for Fill {
    fn from(color: Color) -> Self {
        Self {
            brush: Brush::Solid(color),
            rule: FillRule::default(),
        }
    }
}

/// A pattern of dashes along a stroke. The embedded renderer does not dash.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dash {
    /// Lengths in logical pixels, alternately drawn and skipped, starting
    /// with a drawn one. An odd count is repeated, so `[3.0]` is three on and
    /// three off. A pattern that is empty, has a negative or non-finite
    /// length, or sums to nothing draws the stroke solid, and so does a
    /// non-finite `offset`.
    pub lengths: Vec<f32>,
    /// How far into the pattern the stroke starts, in logical pixels. It
    /// restarts at every subpath.
    pub offset: f32,
}

impl Dash {
    /// The most dashes a renderer cuts a stroke into. A stroke that would
    /// have more, counting its whole length however little of it is in view,
    /// is drawn solid.
    pub const MAX_COUNT: usize = 2048;

    /// A pattern of drawn and skipped `lengths`, in logical pixels, starting at
    /// its beginning. See [`Dash::lengths`] for how it is read.
    pub fn new(lengths: impl Into<Vec<f32>>) -> Self {
        Self {
            lengths: lengths.into(),
            offset: 0.0,
        }
    }

    /// The pattern as pairs of drawn and skipped lengths, or `None` where it
    /// draws the stroke solid.
    #[must_use]
    pub fn pattern(&self) -> Option<Vec<f32>> {
        let sum: f32 = self.lengths.iter().sum();
        let valid = !self.lengths.is_empty()
            && self.offset.is_finite()
            && self
                .lengths
                .iter()
                .all(|length| length.is_finite() && *length >= 0.0)
            && sum.is_finite()
            && sum > 0.0;
        valid.then(|| {
            let mut lengths = self.lengths.clone();
            if lengths.len() % 2 == 1 {
                lengths.extend_from_within(..);
            }
            lengths
        })
    }
}

/// The outline drawn along a path. The default is one pixel of black with
/// mitred corners, butt ends and no dashes.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    /// How thick the outline is, in logical pixels, centred on the path.
    pub width: f32,
    /// The colour of the outline.
    pub color: Color,
    /// How the outline turns a corner.
    pub join: Join,
    /// The longest a mitred corner may be, in stroke widths, from the inside
    /// of the corner to its tip; past it the corner is bevelled. A limit of 1
    /// or less, or one that is not a number or is infinite, bevels every
    /// corner.
    pub miter_limit: f32,
    /// How the outline ends, at the ends of an open subpath and of each dash.
    pub cap: Cap,
    /// A dash pattern, or `None` for a solid outline.
    pub dash: Option<Dash>,
}

impl Default for Stroke {
    fn default() -> Self {
        Self {
            width: 1.0,
            color: Color(0, 0, 0, 255),
            join: Join::Miter,
            miter_limit: 4.0,
            cap: Cap::Butt,
            dash: None,
        }
    }
}

impl Path {
    /// An empty path.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A rectangle with rounded corners, wound clockwise from the top edge.
    /// The radius is kept to half the shorter side, so a radius larger than
    /// the rectangle gives a stadium or a circle; a radius of zero or less
    /// gives square corners.
    #[must_use]
    pub fn rounded_rect(rect: Rect, radius: f32) -> Self {
        Self::rounded_rect_corners(rect, Corners::all(radius))
    }

    /// A rectangle with a radius of its own at each corner, wound clockwise from
    /// the top edge. The radii are limited by [`Corners::limited`], so that
    /// four equal ones give what [`Path::rounded_rect`] does; a corner of zero
    /// radius is square.
    #[must_use]
    pub fn rounded_rect_corners(rect: Rect, corners: Corners) -> Self {
        // The control-point distance that makes a cubic follow a quarter
        // circle to within a fraction of a percent.
        const ARC: f32 = 0.552_284_7;
        let Corners {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        } = corners.limited(rect.width, rect.height);
        let (left, top) = (rect.x, rect.y);
        let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
        let at = |x, y| Point { x, y };
        // Ten segments with four round corners, five with none: one allocation.
        let mut path = Self {
            segments: Vec::with_capacity(
                if top_left + top_right + bottom_right + bottom_left > 0.0 {
                    10
                } else {
                    5
                },
            ),
        };
        path.move_to(at(left + top_left, top))
            .line_to(at(right - top_right, top));
        if top_right > 0.0 {
            let k = top_right * ARC;
            path.cubic_to(
                at(right - top_right + k, top),
                at(right, top + top_right - k),
                at(right, top + top_right),
            );
        }
        path.line_to(at(right, bottom - bottom_right));
        if bottom_right > 0.0 {
            let k = bottom_right * ARC;
            path.cubic_to(
                at(right, bottom - bottom_right + k),
                at(right - bottom_right + k, bottom),
                at(right - bottom_right, bottom),
            );
        }
        path.line_to(at(left + bottom_left, bottom));
        if bottom_left > 0.0 {
            let k = bottom_left * ARC;
            path.cubic_to(
                at(left + bottom_left - k, bottom),
                at(left, bottom - bottom_left + k),
                at(left, bottom - bottom_left),
            );
        }
        // Square at the top left, the close is the run up the left edge.
        if top_left > 0.0 {
            let k = top_left * ARC;
            path.line_to(at(left, top + top_left)).cubic_to(
                at(left, top + top_left - k),
                at(left + top_left - k, top),
                at(left + top_left, top),
            );
        }
        path.close();
        path
    }

    /// Starts a new subpath at `to`, without drawing to it.
    pub fn move_to(&mut self, to: Point) -> &mut Self {
        self.segments.push(Segment::Move(to));
        self
    }

    /// Adds a straight line from the current point to `to`.
    pub fn line_to(&mut self, to: Point) -> &mut Self {
        self.segments.push(Segment::Line(to));
        self
    }

    /// Adds a quadratic curve from the current point to `to`, bent toward
    /// `control`.
    pub fn quad_to(&mut self, control: Point, to: Point) -> &mut Self {
        self.segments.push(Segment::Quad(control, to));
        self
    }

    /// Adds a cubic curve from the current point to `to`, shaped by the control
    /// points `first` and `second`.
    pub fn cubic_to(&mut self, first: Point, second: Point, to: Point) -> &mut Self {
        self.segments.push(Segment::Cubic(first, second, to));
        self
    }

    /// Joins the subpath back to where it started with a straight edge, and
    /// ends it.
    pub fn close(&mut self) -> &mut Self {
        self.segments.push(Segment::Close);
        self
    }

    /// Every segment, in the order they were added.
    #[must_use]
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// The smallest rectangle holding every point and control point, so the
    /// whole shape, not counting the width of a stroke. A path with no points
    /// gives `Rect::default()`.
    #[must_use]
    pub fn bounds(&self) -> Rect {
        let mut points = self.segments.iter().flat_map(|segment| match *segment {
            Segment::Move(a) | Segment::Line(a) => [Some(a), None, None],
            Segment::Quad(a, b) => [Some(a), Some(b), None],
            Segment::Cubic(a, b, c) => [Some(a), Some(b), Some(c)],
            Segment::Close => [None; 3],
        });
        let Some(first) = points.find_map(|point| point) else {
            return Rect::default();
        };
        let (mut low, mut high) = (first, first);
        for point in points.flatten() {
            low = Point {
                x: low.x.min(point.x),
                y: low.y.min(point.y),
            };
            high = Point {
                x: high.x.max(point.x),
                y: high.y.max(point.y),
            };
        }
        Rect {
            x: low.x,
            y: low.y,
            width: high.x - low.x,
            height: high.y - low.y,
        }
    }

    /// A copy of the path with every point moved by `offset`.
    #[must_use]
    pub fn translated(&self, offset: Point) -> Self {
        self.mapped(|point| Point {
            x: point.x + offset.x,
            y: point.y + offset.y,
        })
    }

    /// A copy of the path `factor` times as large, about the origin.
    #[must_use]
    pub fn scaled(&self, factor: f32) -> Self {
        self.mapped(|point| Point {
            x: point.x * factor,
            y: point.y * factor,
        })
    }

    fn mapped(&self, moved: impl Fn(Point) -> Point) -> Self {
        Self {
            segments: self
                .segments
                .iter()
                .map(|segment| match *segment {
                    Segment::Move(a) => Segment::Move(moved(a)),
                    Segment::Line(a) => Segment::Line(moved(a)),
                    Segment::Quad(a, b) => Segment::Quad(moved(a), moved(b)),
                    Segment::Cubic(a, b, c) => Segment::Cubic(moved(a), moved(b), moved(c)),
                    Segment::Close => Segment::Close,
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    /// Where each segment of `path` ends, or none for the close.
    fn ends(path: &Path) -> Vec<Option<(f32, f32)>> {
        path.segments()
            .iter()
            .map(|segment| match *segment {
                Segment::Move(to) | Segment::Line(to) | Segment::Cubic(_, _, to) => {
                    Some((to.x, to.y))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_rounded_rect_stays_inside_its_rectangle_and_clamps_the_radius() {
        let rect = Rect {
            x: 10.0,
            y: 20.0,
            width: 40.0,
            height: 12.0,
        };
        let stadium = |(left, top, right, bottom): (f32, f32, f32, f32)| {
            let (width, height) = (right - left, bottom - top);
            let radius = width.min(height) / 2.0;
            [
                Some((left + radius, top)),
                Some((right - radius, top)),
                Some((right, top + radius)),
                Some((right, bottom - radius)),
                Some((right - radius, bottom)),
                Some((left + radius, bottom)),
                Some((left, bottom - radius)),
                Some((left, top + radius)),
                Some((left + radius, top)),
                None,
            ]
        };
        // Clamped to a stadium: the straight runs along the top and bottom are as
        // long as the difference of the sides, and none are left at the ends.
        for radius in [100.0, 6.0, f32::INFINITY] {
            let path = Path::rounded_rect(rect, radius);
            assert_eq!(path.bounds(), rect, "{radius}");
            assert_eq!(
                ends(&path),
                stadium((10.0, 20.0, 50.0, 32.0)),
                "radius {radius}"
            );
        }
        // The other way round, taller than wide.
        let tall = Rect {
            x: 10.0,
            y: 20.0,
            width: 12.0,
            height: 40.0,
        };
        let path = Path::rounded_rect(tall, 100.0);
        assert_eq!(path.bounds(), tall);
        assert_eq!(ends(&path), stadium((10.0, 20.0, 22.0, 60.0)));
        // Under the limit it is the radius asked for.
        let path = Path::rounded_rect(rect, 3.0);
        assert_eq!(path.bounds(), rect);
        assert_eq!(path.segments().len(), 10);
        assert_eq!(
            ends(&path)[..3],
            [Some((13.0, 20.0)), Some((47.0, 20.0)), Some((50.0, 23.0))]
        );
        // The corner is a quarter circle to a fraction of a percent: the middle of
        // the curve is `radius * (1 - 1/sqrt(2))` in from the corner.
        let Segment::Cubic(a, b, to) = path.segments()[2] else {
            panic!("a corner is a cubic")
        };
        let middle = |p: f32, q: f32, r: f32, s: f32| (p + 3.0 * q + 3.0 * r + s) / 8.0;
        let (x, y) = (middle(47.0, a.x, b.x, to.x), middle(20.0, a.y, b.y, to.y));
        let inset = 3.0 * (1.0 - core::f32::consts::FRAC_1_SQRT_2);
        assert!(
            (50.0 - x - inset).abs() < 0.01 && (y - 20.0 - inset).abs() < 0.01,
            "{x} {y}"
        );
        // A square is a circle, with no straight run at all.
        let square = Rect {
            width: 12.0,
            ..rect
        };
        assert_eq!(
            ends(&Path::rounded_rect(square, 50.0)),
            stadium((10.0, 20.0, 22.0, 32.0))
        );
        // No radius, a negative one, or one that is not a number: square corners.
        for radius in [0.0, -3.0, f32::NEG_INFINITY, f32::NAN] {
            let path = Path::rounded_rect(rect, radius);
            assert_eq!(path.bounds(), rect, "{radius}");
            assert_eq!(
                ends(&path),
                [
                    Some((10.0, 20.0)),
                    Some((50.0, 20.0)),
                    Some((50.0, 32.0)),
                    Some((10.0, 32.0)),
                    None,
                ],
                "radius {radius}"
            );
        }
    }

    use super::*;
    use alloc::vec;

    #[test]
    fn bounds_hold_the_control_points_too() {
        let mut path = Path::new();
        path.move_to(Point { x: 2.0, y: 3.0 })
            .quad_to(Point { x: 6.0, y: -1.0 }, Point { x: 10.0, y: 3.0 })
            .close();
        let bounds = path.bounds();
        assert_eq!(
            (bounds.x, bounds.y, bounds.width, bounds.height),
            (2.0, -1.0, 8.0, 4.0)
        );
        assert_eq!(path.translated(Point { x: 1.0, y: 1.0 }).bounds().x, 3.0);
        assert_eq!(Path::new().bounds(), Rect::default());
    }

    #[test]
    fn a_dash_pattern_pairs_up_and_rejects_what_draws_nothing() {
        assert_eq!(Dash::new([3.0]).pattern(), Some(vec![3.0, 3.0]));
        assert_eq!(Dash::new([2.0, 1.0]).pattern(), Some(vec![2.0, 1.0]));
        assert_eq!(Dash::new([0.0, 4.0]).pattern(), Some(vec![0.0, 4.0]));
        for bad in [vec![], vec![0.0, 0.0], vec![-1.0, 2.0], vec![f32::NAN, 1.0]] {
            assert_eq!(Dash::new(bad).pattern(), None);
        }
        let offset = Dash {
            offset: f32::INFINITY,
            ..Dash::new([1.0, 1.0])
        };
        assert_eq!(offset.pattern(), None);
    }
}
