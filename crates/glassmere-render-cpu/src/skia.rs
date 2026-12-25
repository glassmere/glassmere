//! Scene geometry as tiny-skia takes it: paths, strokes, dashes and
//! transforms. No pixels are touched here.
use glassmere_scene::{Affine, Corners, Dash, Path, Point, Rect, Segment, Stroke};
use tiny_skia::{PathBuilder, Transform};

/// A rectangle with corners of `radius`, in logical coordinates.
pub(crate) fn rounded(rect: Rect, radius: f32) -> Option<tiny_skia::Path> {
    rounded_corners(rect, Corners::all(radius))
}

/// A rectangle with its own radius at each corner, in logical coordinates,
/// limited to what the rectangle holds.
pub(crate) fn rounded_corners(rect: Rect, corners: Corners) -> Option<tiny_skia::Path> {
    let bounds = tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.width, rect.height)?;
    let corners = corners.limited(rect.width, rect.height);
    if corners == Corners::ZERO {
        return Some(PathBuilder::from_rect(bounds));
    }
    let Corners {
        top_left,
        top_right,
        bottom_right,
        bottom_left,
    } = corners;
    // The cubic that stands in for a quarter circle.
    let bend = |radius: f32| radius * 0.447_715_2;
    let (left, top, right, bottom) = (rect.x, rect.y, rect.x + rect.width, rect.y + rect.height);
    let mut path = PathBuilder::new();
    path.move_to(left + top_left, top);
    path.line_to(right - top_right, top);
    if top_right > 0.0 {
        let bend = bend(top_right);
        path.cubic_to(right - bend, top, right, top + bend, right, top + top_right);
    }
    path.line_to(right, bottom - bottom_right);
    if bottom_right > 0.0 {
        let bend = bend(bottom_right);
        path.cubic_to(
            right,
            bottom - bend,
            right - bend,
            bottom,
            right - bottom_right,
            bottom,
        );
    }
    path.line_to(left + bottom_left, bottom);
    if bottom_left > 0.0 {
        let bend = bend(bottom_left);
        path.cubic_to(
            left + bend,
            bottom,
            left,
            bottom - bend,
            left,
            bottom - bottom_left,
        );
    }
    if top_left > 0.0 {
        path.line_to(left, top + top_left);
        let bend = bend(top_left);
        path.cubic_to(left, top + bend, left + bend, top, left + top_left, top);
    }
    path.close();
    path.finish()
}

pub(crate) fn skia_stroke(stroke: &Stroke) -> tiny_skia::Stroke {
    use glassmere_scene::{Cap, Join};
    tiny_skia::Stroke {
        width: stroke.width,
        // A limit that is not a number bevels every corner.
        miter_limit: if stroke.miter_limit.is_finite() {
            stroke.miter_limit
        } else {
            0.0
        },
        line_cap: match stroke.cap {
            Cap::Round => tiny_skia::LineCap::Round,
            Cap::Square => tiny_skia::LineCap::Square,
            _ => tiny_skia::LineCap::Butt,
        },
        line_join: match stroke.join {
            Join::Round => tiny_skia::LineJoin::Round,
            Join::Bevel => tiny_skia::LineJoin::Bevel,
            _ => tiny_skia::LineJoin::Miter,
        },
        dash: None,
    }
}

/// The stroke's dashes, if it has a pattern that draws any and the path is
/// not cut into more of them than `Dash::MAX_COUNT`. A path without length is
/// a dot, which tiny-skia would leave out.
pub(crate) fn skia_dash(stroke: &Stroke, path: &Path, scale: f32) -> Option<tiny_skia::StrokeDash> {
    let dash = stroke.dash.as_ref()?;
    let mut pattern = dash.pattern()?;
    let cycle: f32 = pattern.iter().sum();
    let count = length(path) / cycle * pattern.len() as f32 / 2.0;
    if count.is_nan() || count == 0.0 || count > Dash::MAX_COUNT as f32 {
        return None;
    }
    // tiny-skia draws a square upright where a line has no length. A hundredth
    // of a pixel, taken from the gap, turns the dot along its line.
    if stroke.cap == glassmere_scene::Cap::Square {
        for [drawn, gap] in pattern.as_chunks_mut().0 {
            if *drawn == 0.0 {
                *drawn = (0.01 / scale).min(*gap);
                *gap -= *drawn;
            }
        }
    }
    tiny_skia::StrokeDash::new(pattern, dash.offset)
}

/// How long the path is, its curves measured at sixteen points each.
fn length(path: &Path) -> f32 {
    let mut total = 0.0;
    let (mut start, mut last) = (Point::default(), Point::default());
    let mut step = |from: Point, to: Point| {
        total += (to.x - from.x).hypot(to.y - from.y);
        to
    };
    for segment in path.segments() {
        match *segment {
            Segment::Move(to) => {
                start = to;
                last = to;
            }
            Segment::Line(to) => last = step(last, to),
            Segment::Quad(control, to) => {
                let from = last;
                for index in 1..=16 {
                    let t = index as f32 / 16.0;
                    let u = 1.0 - t;
                    let at = Point {
                        x: u * u * from.x + 2.0 * u * t * control.x + t * t * to.x,
                        y: u * u * from.y + 2.0 * u * t * control.y + t * t * to.y,
                    };
                    last = step(last, at);
                }
            }
            Segment::Cubic(first, second, to) => {
                let from = last;
                for index in 1..=16 {
                    let t = index as f32 / 16.0;
                    let u = 1.0 - t;
                    let at = Point {
                        x: u * u * u * from.x
                            + 3.0 * u * u * t * first.x
                            + 3.0 * u * t * t * second.x
                            + t * t * t * to.x,
                        y: u * u * u * from.y
                            + 3.0 * u * u * t * first.y
                            + 3.0 * u * t * t * second.y
                            + t * t * t * to.y,
                    };
                    last = step(last, at);
                }
            }
            Segment::Close => last = step(last, start),
            _ => {}
        }
    }
    total
}

/// All that `path` can cover, not counting the width of a stroke.
pub(crate) fn drawn_bounds(path: &Path) -> Rect {
    let bounds = path.bounds();
    // With no move to begin at, a path starts at the origin, which is none of
    // its points.
    if matches!(path.segments().first(), Some(Segment::Move(_))) {
        return bounds;
    }
    let (right, bottom) = (bounds.x + bounds.width, bounds.y + bounds.height);
    let (x, y) = (bounds.x.min(0.0), bounds.y.min(0.0));
    Rect {
        x,
        y,
        width: right.max(0.0) - x,
        height: bottom.max(0.0) - y,
    }
}

pub(crate) fn skia_path(path: &Path) -> Option<tiny_skia::Path> {
    let mut builder = PathBuilder::new();
    for segment in path.segments() {
        match *segment {
            Segment::Move(a) => builder.move_to(a.x, a.y),
            Segment::Line(a) => builder.line_to(a.x, a.y),
            Segment::Quad(a, b) => builder.quad_to(a.x, a.y, b.x, b.y),
            Segment::Cubic(a, b, c) => builder.cubic_to(a.x, a.y, b.x, b.y, c.x, c.y),
            Segment::Close => builder.close(),
            _ => debug_assert!(false, "unhandled path segment {segment:?}"),
        }
    }
    builder.finish()
}

pub(crate) fn affine(affine: Affine) -> Transform {
    Transform::from_row(affine.a, affine.b, affine.c, affine.d, affine.e, affine.f)
}

/// Moves what a transform draws so that pixel `corner` of the surface becomes
/// the origin: everything is painted into a buffer covering `corner` alone,
/// which is how clipping is enforced here.
pub(crate) fn toward(transform: Transform, corner: [u32; 4]) -> Transform {
    transform.post_translate(-(corner[0] as f32), -(corner[1] as f32))
}
