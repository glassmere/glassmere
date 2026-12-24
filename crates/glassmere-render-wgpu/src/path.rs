//! Paths as triangles. lyon flattens the curves and fills the polygons; the
//! edges are anti-aliased by a fringe one device pixel wide whose coverage
//! falls from 1 to 0, half inside the outline and half outside it, as the
//! CPU renderer's coverage does. Strokes become outlines filled the same way.

use glassmere_scene::{Cap, Dash, FillRule, Join, Path, Point, Rect, Segment, Stroke};
use lyon_tessellation::path::Path as LyonPath;
use lyon_tessellation::path::PathEvent;
use lyon_tessellation::path::iterator::PathIterator;
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillTessellator, FillVertex, VertexBuffers, math,
};

/// A corner of a triangle in logical coordinates, and how much of a pixel
/// there the shape covers.
pub(crate) type Corner = (Point, f32);

/// How far a flattened curve may stray from the real one, in device pixels.
const TOLERANCE: f32 = 0.2;
/// The most arc pieces one round join or cap is cut into.
const MAX_ARC_PIECES: usize = 1024;

/// Triangles covering `path` filled by `rule`, where a device pixel is
/// `pixel` logical units wide.
pub(crate) fn fill(path: &Path, rule: FillRule, pixel: f32, out: &mut Vec<Corner>) {
    let rings: Vec<Vec<Point>> = polylines(path, pixel)
        .into_iter()
        .map(|(points, _)| points)
        .filter(|points| points.len() >= 3)
        .collect();
    fill_rings(&rings, rule, pixel, out);
}

/// How far a stroke reaches from its path, in the stroke's own units: a mitre
/// at most the limit's worth of widths, the other joins and the caps one. A
/// line under `pixel` wide is drawn that wide.
pub(crate) fn reach(stroke: &Stroke, pixel: f32) -> f32 {
    let widths = if stroke.join == Join::Miter && stroke.miter_limit.is_finite() {
        stroke.miter_limit.max(1.0)
    } else {
        1.0
    };
    stroke.width.max(pixel) * widths
}

/// Triangles covering the outline `stroke.width` wide drawn along `path`,
/// where `visible` is the part of the plane that is drawn: dashes that cannot
/// reach it are left out. Below a pixel the line is drawn a pixel wide and
/// fainter, the result returned as the factor to scale its alpha by.
pub(crate) fn stroke(
    path: &Path,
    stroke: &Stroke,
    visible: Rect,
    pixel: f32,
    out: &mut Vec<Corner>,
) -> f32 {
    let faint = (stroke.width / pixel).min(1.0);
    let half = stroke.width.max(pixel) / 2.0;
    let mut lines = polylines(path, pixel);
    if let Some(dash) = &stroke.dash
        && let Some(pattern) = dash.pattern()
    {
        lines = dashed(lines, &pattern, dash.offset, stroke.cap, pixel);
        let margin = reach(stroke, pixel) + pixel;
        lines.retain(|(points, _)| near(points, margin, visible));
    }
    // A limit that is not a number bevels every corner.
    let joining = Joining {
        join: stroke.join,
        limit: if stroke.miter_limit.is_finite() {
            stroke.miter_limit
        } else {
            0.0
        },
        pixel,
    };
    let open_ring = |points: &[Point]| {
        let mut ring = offset(points, false, half, &joining);
        let end = points.len() - 1;
        cap(
            &mut ring,
            points[end],
            points[end - 1],
            half,
            stroke.cap,
            pixel,
        );
        let mut back = points.to_vec();
        back.reverse();
        ring.extend(offset(&back, false, half, &joining));
        cap(
            &mut ring,
            back[back.len() - 1],
            back[back.len() - 2],
            half,
            stroke.cap,
            pixel,
        );
        ring
    };
    let mut rings = Vec::new();
    for (points, closed) in lines {
        if points.len() < 2 {
            continue;
        }
        if points.iter().all(|point| *point == points[0]) {
            if let Some(dot) = dot(points[0], half, stroke.cap, pixel) {
                rings.push(dot);
            }
        } else if closed && points.len() >= 3 {
            rings.push(offset(&points, true, half, &joining));
            let mut back = points;
            back.reverse();
            rings.push(offset(&back, true, half, &joining));
        } else if closed {
            // Two points, joined at both ends: one outline round the line.
            rings.push(offset(&points, true, half, &joining));
        } else {
            let length: f32 = points
                .windows(2)
                .map(|pair| sub(pair[1], pair[0]).x.hypot(sub(pair[1], pair[0]).y))
                .sum();
            let reached = if stroke.cap == Cap::Butt {
                length
            } else {
                length + 2.0 * half
            };
            if reached >= pixel {
                rings.push(open_ring(&points));
                continue;
            }
            // Shorter than the pixel it is drawn in, which a half-pixel
            // inset at each end would turn inside out: stretch it to one
            // pixel and take the difference from its coverage instead.
            let (first, last) = (points[0], points[points.len() - 1]);
            let middle = Point {
                x: (first.x + last.x) / 2.0,
                y: (first.y + last.y) / 2.0,
            };
            let direction = left(first, last);
            let along_line = Point {
                x: direction.y,
                y: -direction.x,
            };
            let stretch = (pixel - (reached - length)) / 2.0;
            let ring = open_ring(&[
                along(middle, along_line, -stretch),
                along(middle, along_line, stretch),
            ]);
            let from = out.len();
            fill_rings(&[ring], FillRule::NonZero, pixel, out);
            for corner in &mut out[from..] {
                corner.1 *= reached / pixel;
            }
        }
    }
    fill_rings(&rings, FillRule::NonZero, pixel, out);
    faint
}

/// Whether the points come within `margin` of `visible`.
fn near(points: &[Point], margin: f32, visible: Rect) -> bool {
    let (mut low, mut high) = (points[0], points[0]);
    for point in points {
        low = Point {
            x: low.x.min(point.x),
            y: low.y.min(point.y),
        };
        high = Point {
            x: high.x.max(point.x),
            y: high.y.max(point.y),
        };
    }
    // Written so that points that are not numbers are kept.
    !(high.x + margin < visible.x
        || low.x - margin > visible.x + visible.width
        || high.y + margin < visible.y
        || low.y - margin > visible.y + visible.height)
}

/// The outline of what a cap draws at a stroke of no length, if it draws
/// anything: a circle, or a square with its sides along the axes. It winds as
/// the other outlines of a stroke do, so that where they overlap it adds to
/// them.
fn dot(at: Point, half: f32, cap: Cap, pixel: f32) -> Option<Vec<Point>> {
    match cap {
        Cap::Round => {
            let pieces = arc_pieces(half, 2.0 * std::f32::consts::PI, pixel).max(8);
            Some(
                (0..pieces)
                    .map(|piece| {
                        let angle = -2.0 * std::f32::consts::PI * piece as f32 / pieces as f32;
                        along(
                            at,
                            Point {
                                x: angle.cos(),
                                y: angle.sin(),
                            },
                            half,
                        )
                    })
                    .collect(),
            )
        }
        Cap::Square => Some(
            [(-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (1.0, -1.0)]
                .map(|(x, y)| Point {
                    x: at.x + x * half,
                    y: at.y + y * half,
                })
                .to_vec(),
        ),
        _ => None,
    }
}

/// Each subpath flattened, without repeated points, and whether it was closed.
/// One that was drawn but never left its point has that point twice.
fn polylines(path: &Path, pixel: f32) -> Vec<(Vec<Point>, bool)> {
    // A shape with a point that is not a number has nowhere to be drawn, and
    // so has one with a point so far out that its outline overflows.
    let finite = |point: &Point| point.x.abs() <= 1.0e18 && point.y.abs() <= 1.0e18;
    let drawable = path.segments().iter().all(|segment| match *segment {
        Segment::Move(a) | Segment::Line(a) => finite(&a),
        Segment::Quad(a, b) => finite(&a) && finite(&b),
        Segment::Cubic(a, b, c) => finite(&a) && finite(&b) && finite(&c),
        _ => true,
    });
    if !drawable {
        return Vec::new();
    }
    let point = |point: Point| math::point(point.x, point.y);
    let mut builder = LyonPath::builder();
    let mut open = false;
    let mut start = Point::default();
    let mut last = Point::default();
    for segment in path.segments() {
        let to = match *segment {
            Segment::Move(to) => {
                if open {
                    builder.end(false);
                }
                builder.begin(point(to));
                (open, start) = (true, to);
                last = to;
                continue;
            }
            Segment::Close => {
                if open {
                    builder.end(true);
                    open = false;
                }
                last = start;
                continue;
            }
            Segment::Line(to) | Segment::Quad(_, to) | Segment::Cubic(_, _, to) => to,
            _ => {
                debug_assert!(false, "unhandled path segment {segment:?}");
                continue;
            }
        };
        // A segment with nothing before it starts where the last one ended.
        if !open {
            builder.begin(point(last));
            (open, start) = (true, last);
        }
        match *segment {
            Segment::Line(to) => builder.line_to(point(to)),
            Segment::Quad(control, to) => builder.quadratic_bezier_to(point(control), point(to)),
            Segment::Cubic(first, second, to) => {
                builder.cubic_bezier_to(point(first), point(second), point(to))
            }
            _ => unreachable!(),
        };
        last = to;
    }
    if open {
        builder.end(false);
    }
    let mut lines = Vec::new();
    let mut current = Vec::new();
    let mut drawn = false;
    for event in builder.build().iter().flattened(TOLERANCE * pixel) {
        let push = |points: &mut Vec<Point>, at: math::Point| {
            let at = Point { x: at.x, y: at.y };
            if points.last() != Some(&at) {
                points.push(at);
            }
        };
        match event {
            PathEvent::Begin { at } => {
                current.clear();
                drawn = false;
                push(&mut current, at);
            }
            PathEvent::Line { to, .. } => {
                drawn = true;
                push(&mut current, to);
            }
            PathEvent::End { close, .. } => {
                if current.len() > 1 && current.first() == current.last() {
                    current.pop();
                }
                // A subpath that went nowhere is a point twice over, which
                // strokes draw as a dot where the caps make one.
                if current.len() == 1 && (drawn || close) {
                    current.push(current[0]);
                }
                lines.push((std::mem::take(&mut current), close));
            }
            PathEvent::Quadratic { .. } | PathEvent::Cubic { .. } => {}
        }
    }
    lines
}

/// The length of all the polylines, a closed one with the side that closes it.
fn total_length(lines: &[(Vec<Point>, bool)]) -> f32 {
    lines
        .iter()
        .map(|(points, closed)| {
            let ring = if *closed {
                length(points[points.len() - 1], points[0])
            } else {
                0.0
            };
            points
                .windows(2)
                .map(|pair| length(pair[0], pair[1]))
                .sum::<f32>()
                + ring
        })
        .sum()
}

/// Cuts each polyline into the dashes of `pattern`, pairs of drawn and
/// skipped lengths, starting `offset` into it for every polyline. A closed
/// polyline whose first and last dash meet at its start gets them joined. A
/// dash of no length is a dot for caps that draw one, and nothing for a butt
/// cap. A stroke that would be cut into more than `Dash::MAX_COUNT` dashes, or
/// whose length is not a number, is left whole.
fn dashed(
    lines: Vec<(Vec<Point>, bool)>,
    pattern: &[f32],
    offset: f32,
    cap: Cap,
    pixel: f32,
) -> Vec<(Vec<Point>, bool)> {
    let total = total_length(&lines);
    let cycle: f32 = pattern.iter().sum();
    let count = total / cycle * pattern.len() as f32 / 2.0;
    if !(total.is_finite() && cycle.is_finite() && offset.is_finite())
        || count > Dash::MAX_COUNT as f32
    {
        return lines;
    }
    let mut out = Vec::new();
    for (points, closed) in lines {
        let mut index = 0;
        let mut into = offset.rem_euclid(cycle);
        while into > 0.0 && into >= pattern[index] {
            into -= pattern[index];
            index = (index + 1) % pattern.len();
        }
        let mut remaining = pattern[index] - into;
        let started_on = index % 2 == 0;
        // A dot shows where the pattern starts drawn.
        if points.iter().all(|point| *point == points[0]) {
            if started_on {
                out.push((points, closed));
            }
            continue;
        }
        let mut stops = points.clone();
        if closed {
            stops.push(points[0]);
        }
        let first = out.len();
        let mut current = started_on.then(|| vec![stops[0]]);
        let mut toggled = false;
        for (number, pair) in stops.windows(2).enumerate() {
            let last = number + 2 == stops.len();
            let (a, b) = (pair[0], pair[1]);
            let span = length(a, b);
            if span == 0.0 {
                continue;
            }
            let direction = Point {
                x: (b.x - a.x) / span,
                y: (b.y - a.y) / span,
            };
            let mut at = 0.0;
            loop {
                let step = remaining.min(span - at);
                at += step;
                remaining -= step;
                let here = if at >= span {
                    b
                } else {
                    along(a, direction, at)
                };
                if remaining > 0.0 {
                    // The segment ends inside this stretch of the pattern.
                    if let Some(dash) = current.as_mut()
                        && dash.last() != Some(&here)
                    {
                        dash.push(here);
                    }
                    break;
                }
                toggled = true;
                if index % 2 == 0 {
                    if let Some(mut dash) = current.take() {
                        let nothing = dash.len() == 1 && dash.last() == Some(&here);
                        if dash.last() != Some(&here) {
                            dash.push(here);
                        } else if nothing && cap != Cap::Butt {
                            // A dash of no length is a dot where the caps say.
                            dash.push(along(here, direction, pixel * 0.01));
                        }
                        if !nothing || cap != Cap::Butt {
                            out.push((dash, false));
                        }
                    }
                } else if at < span || !last {
                    current = Some(vec![here]);
                }
                index = (index + 1) % pattern.len();
                remaining = pattern[index];
            }
        }
        match current {
            Some(_) if closed && !toggled => out.push((points, true)),
            Some(mut dash) if closed && started_on && out.len() > first => {
                dash.extend_from_slice(&out[first].0[1..]);
                out[first].0 = dash;
            }
            Some(dash) if dash.len() >= 2 => out.push((dash, false)),
            _ => {}
        }
    }
    out
}

fn length(a: Point, b: Point) -> f32 {
    sub(b, a).x.hypot(sub(b, a).y)
}

fn sub(a: Point, b: Point) -> Point {
    Point {
        x: a.x - b.x,
        y: a.y - b.y,
    }
}

fn along(a: Point, direction: Point, by: f32) -> Point {
    Point {
        x: a.x + direction.x * by,
        y: a.y + direction.y * by,
    }
}

/// The unit normal on the left of travelling from `a` to `b`, the side a
/// ring of positive area holds its inside on.
fn left(a: Point, b: Point) -> Point {
    let d = sub(b, a);
    let length = d.x.hypot(d.y);
    if length == 0.0 {
        return Point::default();
    }
    Point {
        x: -d.y / length,
        y: d.x / length,
    }
}

/// How the corners of a stroke are turned.
struct Joining {
    join: Join,
    limit: f32,
    pixel: f32,
}

/// The vector `v` turned by `angle` radians.
fn turned(v: Point, angle: f32) -> Point {
    let (sin, cos) = angle.sin_cos();
    Point {
        x: v.x * cos - v.y * sin,
        y: v.x * sin + v.y * cos,
    }
}

/// How many straight pieces keep an arc of `angle` radians, `radius` from its
/// centre, within the flattening tolerance.
fn arc_pieces(radius: f32, angle: f32, pixel: f32) -> usize {
    let tolerance = TOLERANCE * pixel;
    let step = if radius > tolerance {
        2.0 * (1.0 - tolerance / radius).acos()
    } else {
        std::f32::consts::PI
    };
    ((angle.abs() / step).ceil() as usize).clamp(1, MAX_ARC_PIECES)
}

/// The end of a polyline at `at`, reached from `prev`, whose ring has just run
/// along its left side and is about to run back along its right.
fn cap(ring: &mut Vec<Point>, at: Point, prev: Point, half: f32, cap: Cap, pixel: f32) {
    let normal = left(prev, at);
    let ahead = Point {
        x: normal.y,
        y: -normal.x,
    };
    match cap {
        Cap::Square => {
            for side in [half, -half] {
                ring.push(along(along(at, normal, side), ahead, half));
            }
        }
        Cap::Round => {
            let pieces = arc_pieces(half, std::f32::consts::PI, pixel);
            for piece in 1..pieces {
                let angle = std::f32::consts::PI * piece as f32 / pieces as f32;
                ring.push(along(at, turned(normal, -angle), half));
            }
        }
        _ => {}
    }
}

/// The line `half` to the left of a polyline, joined as `joining` says, and
/// through the corner itself on the inside of a turn.
fn offset(points: &[Point], closed: bool, half: f32, joining: &Joining) -> Vec<Point> {
    let count = points.len();
    let mut out = Vec::with_capacity(count * 2);
    for index in 0..count {
        let at = points[index];
        let before = (index > 0 || closed).then(|| points[(index + count - 1) % count]);
        let after = (index + 1 < count || closed).then(|| points[(index + 1) % count]);
        let (incoming, outgoing) = match (before, after) {
            (Some(before), Some(after)) => (left(before, at), left(at, after)),
            (None, Some(after)) => {
                let normal = left(at, after);
                (normal, normal)
            }
            (Some(before), None) => {
                let normal = left(before, at);
                (normal, normal)
            }
            (None, None) => continue,
        };
        let turn = sub(at, before.unwrap_or(at)).x * sub(after.unwrap_or(at), at).y
            - sub(at, before.unwrap_or(at)).y * sub(after.unwrap_or(at), at).x;
        let cosine = incoming.x * outgoing.x + incoming.y * outgoing.y;
        if incoming == outgoing || cosine > 0.9999 {
            out.push(along(at, incoming, half));
        } else if turn > 0.0 {
            // Turning left: this side is the inside of the corner. Where the
            // two offset edges meet is the corner, unless that is further
            // back than the segments are long; then it goes through the
            // point itself, and the other side covers what that leaves.
            let back = half * ((1.0 - cosine) / (1.0 + cosine)).sqrt();
            let length = |a: Point, b: Point| sub(b, a).x.hypot(sub(b, a).y);
            let shortest = length(before.unwrap_or(at), at).min(length(at, after.unwrap_or(at)));
            if back <= shortest {
                let sum = Point {
                    x: incoming.x + outgoing.x,
                    y: incoming.y + outgoing.y,
                };
                out.push(along(at, sum, half / (1.0 + cosine)));
            } else {
                out.push(along(at, incoming, half));
                out.push(at);
                out.push(along(at, outgoing, half));
            }
        } else {
            // The miter is 1 / cos(θ / 2) half widths long.
            let sum = Point {
                x: incoming.x + outgoing.x,
                y: incoming.y + outgoing.y,
            };
            let squared = (1.0 + cosine) / 2.0;
            if joining.join == Join::Miter && squared > 0.0 && 1.0 / squared.sqrt() <= joining.limit
            {
                out.push(along(at, sum, half / (1.0 + cosine)));
            } else {
                out.push(along(at, incoming, half));
                if joining.join == Join::Round {
                    let angle = -cosine.clamp(-1.0, 1.0).acos();
                    let pieces = arc_pieces(half, angle, joining.pixel);
                    for piece in 1..pieces {
                        let by = angle * piece as f32 / pieces as f32;
                        out.push(along(at, turned(incoming, by), half));
                    }
                }
                out.push(along(at, outgoing, half));
            }
        }
    }
    out
}

/// The edges of rings by the rows of the shape they cross, so that how many
/// times the rings wind around a point is counted from one row's edges.
struct Edges {
    top: f32,
    row: f32,
    rows: Vec<Vec<(Point, Point)>>,
}

impl Edges {
    fn new(rings: &[Vec<Point>]) -> Self {
        let count: usize = rings.iter().map(Vec::len).sum();
        let (mut top, mut bottom) = (f32::INFINITY, f32::NEG_INFINITY);
        for point in rings.iter().flatten() {
            top = top.min(point.y);
            bottom = bottom.max(point.y);
        }
        let rows = ((count as f32).sqrt().ceil() as usize).max(1);
        let row = ((bottom - top) / rows as f32).max(f32::MIN_POSITIVE);
        let mut edges = Self {
            top,
            row,
            rows: vec![Vec::new(); rows],
        };
        for ring in rings {
            for (index, a) in ring.iter().enumerate() {
                let b = ring[(index + 1) % ring.len()];
                let (first, last) = (edges.index(a.y.min(b.y)), edges.index(a.y.max(b.y)));
                for row in &mut edges.rows[first..=last] {
                    row.push((*a, b));
                }
            }
        }
        edges
    }

    fn index(&self, y: f32) -> usize {
        (((y - self.top) / self.row).max(0.0) as usize).min(self.rows.len() - 1)
    }

    /// Whether `rule` takes the point as inside.
    fn covers(&self, point: Point, rule: FillRule) -> bool {
        let winding = self.winding(point);
        match rule {
            FillRule::EvenOdd => winding % 2 != 0,
            _ => winding != 0,
        }
    }

    /// Counter-clockwise positive, in the sense `left` points inward.
    fn winding(&self, point: Point) -> i32 {
        let mut winding = 0;
        for (a, b) in &self.rows[self.index(point.y)] {
            let side = (b.x - a.x) * (point.y - a.y) - (point.x - a.x) * (b.y - a.y);
            if a.y <= point.y {
                if b.y > point.y && side > 0.0 {
                    winding += 1;
                }
            } else if b.y <= point.y && side < 0.0 {
                winding -= 1;
            }
        }
        winding
    }
}

/// The rings with a point added wherever one of their edges crosses
/// another, so that along each edge between two points the shape stays on
/// the same sides of it; `None` when no edge crosses another.
fn split_at_crossings(rings: &[Vec<Point>]) -> Option<Vec<Vec<Point>>> {
    // The common shapes, a circle or a rounded rectangle, need no search.
    if let [ring] = rings
        && convex(ring)
    {
        return None;
    }
    // Swept along x, so that each edge is only tried against those its
    // span overlaps: a long row of dashes is not every edge against every other.
    let mut spans: Vec<(f32, f32, Point, Point, usize)> = rings
        .iter()
        .flat_map(|ring| (0..ring.len()).map(|index| (ring[index], ring[(index + 1) % ring.len()])))
        .enumerate()
        .map(|(index, (a, b))| (a.x.min(b.x), a.x.max(b.x), a, b, index))
        .collect();
    spans.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut cuts: Vec<(usize, f32)> = Vec::new();
    for (place, &(_, right, a, b, first)) in spans.iter().enumerate() {
        let (top, bottom) = (a.y.min(b.y), a.y.max(b.y));
        for &(left, _, c, d, second) in &spans[place + 1..] {
            if left > right {
                break;
            }
            // Edges that meet end to end do not cross.
            if c.y.max(d.y) < top || c.y.min(d.y) > bottom || a == d || b == c || a == c || b == d {
                continue;
            }
            if let Some(t) = crossing(a, b, c, d) {
                cuts.push((first, t));
            }
            if let Some(t) = crossing(c, d, a, b) {
                cuts.push((second, t));
            }
        }
    }
    if cuts.is_empty() {
        return None;
    }
    cuts.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut cuts = cuts.into_iter().peekable();
    let mut edge = 0;
    Some(
        rings
            .iter()
            .map(|ring| {
                let mut out = Vec::with_capacity(ring.len());
                for (index, &a) in ring.iter().enumerate() {
                    let b = ring[(index + 1) % ring.len()];
                    out.push(a);
                    while let Some((_, t)) = cuts.next_if(|cut| cut.0 == edge) {
                        let point = along(a, sub(b, a), t);
                        if out.last() != Some(&point) && point != b {
                            out.push(point);
                        }
                    }
                    edge += 1;
                }
                out
            })
            .collect(),
    )
}

/// Whether the ring turns one way only and goes round once, which no ring
/// whose edges cross does: along it, x and y each change direction twice.
fn convex(ring: &[Point]) -> bool {
    let count = ring.len();
    let (mut turn, mut across, mut down) = (0.0f32, 0, 0);
    let (mut last_dx, mut last_dy) = (0.0f32, 0.0f32);
    // Twice round, counting on the second: the first finds the directions
    // the last edges left.
    for index in 0..2 * count {
        let (a, b, c) = (
            ring[index % count],
            ring[(index + 1) % count],
            ring[(index + 2) % count],
        );
        let (ab, bc) = (sub(b, a), sub(c, b));
        let cross = ab.x * bc.y - ab.y * bc.x;
        if cross * turn < 0.0 {
            return false;
        }
        if cross != 0.0 {
            turn = cross;
        }
        let counting = index >= count;
        if ab.x != 0.0 {
            across += usize::from(counting && ab.x * last_dx < 0.0);
            last_dx = ab.x;
        }
        if ab.y != 0.0 {
            down += usize::from(counting && ab.y * last_dy < 0.0);
            last_dy = ab.y;
        }
    }
    across <= 2 && down <= 2
}

/// How far along `a` to `b` the segment `c` to `d` crosses it, if it does
/// somewhere between the ends of the first and on or between those of the
/// second.
fn crossing(a: Point, b: Point, c: Point, d: Point) -> Option<f32> {
    let (ab, cd, ac) = (sub(b, a), sub(d, c), sub(c, a));
    let denominator = ab.x * cd.y - ab.y * cd.x;
    if denominator == 0.0 {
        return None;
    }
    let t = (ac.x * cd.y - ac.y * cd.x) / denominator;
    let u = (ac.x * ab.y - ac.y * ab.x) / denominator;
    (t > 0.0 && t < 1.0 && (0.0..=1.0).contains(&u)).then_some(t)
}

/// The inner and outer fringe corners of where each edge of `ring` starts
/// and ends, half a pixel either side of the outline, given the side of each
/// edge its outside is on.
fn offsets(
    ring: &[Point],
    sides: &[f32],
    half: f32,
    starts: &mut Vec<(Point, Point)>,
    ends: &mut Vec<(Point, Point)>,
) {
    let count = ring.len();
    starts.clear();
    ends.clear();
    for (index, point) in ring.iter().enumerate() {
        let before = (index + count - 1) % count;
        let (incoming, outgoing) = (
            left(ring[before], *point),
            left(*point, ring[(index + 1) % count]),
        );
        let sum = Point {
            x: incoming.x + outgoing.x,
            y: incoming.y + outgoing.y,
        };
        let cosine = incoming.x * outgoing.x + incoming.y * outgoing.y;
        // Half a pixel from both edges, limited at sharp corners.
        let reach = half / (1.0 + cosine).max(0.25);
        // Where an edge crosses another the outside can change sides:
        // each part then ends offset its own way, along its own normal.
        if sides[before] * sides[index] < 0.0 {
            ends.push((
                along(*point, incoming, -half * sides[before]),
                along(*point, incoming, half * sides[before]),
            ));
            starts.push((
                along(*point, outgoing, -half * sides[index]),
                along(*point, outgoing, half * sides[index]),
            ));
            continue;
        }
        let side = if sides[before] == sides[index] {
            sides[index]
        } else {
            sides[before] + sides[index]
        };
        let shared = (
            along(*point, sum, -reach * side),
            along(*point, sum, reach * side),
        );
        ends.push(shared);
        starts.push(shared);
    }
    // Each edge runs from its start at its first point to its end at
    // the next, where the end of an edge is listed with that point.
    ends.rotate_left(1);
}

/// Fills closed rings by `rule`. Each edge with the shape on one
/// side only gets the fringe on the other.
fn fill_rings(rings: &[Vec<Point>], rule: FillRule, pixel: f32, out: &mut Vec<Corner>) {
    let half = pixel / 2.0;
    // An edge that crosses another has the shape on different sides of it
    // before and after, so each part is fringed on its own.
    let split = split_at_crossings(rings);
    let rings = split.as_deref().unwrap_or(rings);
    let edges = Edges::new(rings);
    let mut inner_path = LyonPath::builder();
    let mut sides = Vec::new();
    // The offset fill and fringe corners, inside and outside, of where
    // each edge starts and ends.
    let mut starts = Vec::new();
    let mut ends = Vec::new();
    let mut fringe = Vec::new();
    for ring in rings.iter().filter(|ring| ring.len() >= 3) {
        let count = ring.len();
        // Along the left normal: 1 when the outside is that way, -1 when
        // it is the other, 0 when the shape is on both sides.
        sides.clear();
        sides.extend((0..count).map(|index| {
            let (a, b) = (ring[index], ring[(index + 1) % count]);
            let middle = Point {
                x: (a.x + b.x) / 2.0,
                y: (a.y + b.y) / 2.0,
            };
            let normal = left(a, b);
            let filled = |by: f32| edges.covers(along(middle, normal, by), rule);
            match (filled(half / 2.0), filled(-half / 2.0)) {
                (false, true) => 1.0,
                (true, false) => -1.0,
                _ => 0.0,
            }
        }));
        offsets(ring, &sides, half, &mut starts, &mut ends);
        inner_path.begin(math::point(starts[0].0.x, starts[0].0.y));
        for at in 0..count {
            let (end, next) = (ends[at].0, starts[(at + 1) % count].0);
            inner_path.line_to(math::point(end.x, end.y));
            if next != end {
                inner_path.line_to(math::point(next.x, next.y));
            }
        }
        inner_path.end(true);
        for at in 0..count {
            if sides[at] == 0.0 {
                continue;
            }
            let ((inner, outer), (inner_end, outer_end)) = (starts[at], ends[at]);
            fringe.extend([
                (inner, 1.0),
                (outer, 0.0),
                (outer_end, 0.0),
                (inner, 1.0),
                (outer_end, 0.0),
                (inner_end, 1.0),
            ]);
        }
    }
    let mut buffers: VertexBuffers<Point, u32> = VertexBuffers::new();
    let filled = FillTessellator::new().tessellate_path(
        &inner_path.build(),
        &FillOptions::default().with_fill_rule(match rule {
            FillRule::EvenOdd => lyon_tessellation::FillRule::EvenOdd,
            _ => lyon_tessellation::FillRule::NonZero,
        }),
        &mut BuffersBuilder::new(&mut buffers, |vertex: FillVertex| {
            let at = vertex.position();
            Point { x: at.x, y: at.y }
        }),
    );
    if filled.is_ok() {
        out.extend(
            buffers
                .indices
                .iter()
                .map(|index| (buffers.vertices[*index as usize], 1.0)),
        );
    }
    out.extend(fringe);
}

#[cfg(test)]
mod tests;
