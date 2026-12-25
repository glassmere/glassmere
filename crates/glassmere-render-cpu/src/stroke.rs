//! The outline of a stroke. tiny-skia has one of its own, but that leaves
//! holes where the stroke is wider than a bend, gives a curve up halfway where
//! it nearly stops, and bends one towards the corner of a square cap.
use glassmere_scene::{Cap, Join, Stroke};
use tiny_skia::{Path, PathBuilder, PathSegment, Point};

/// The most pieces that an arc is cut into.
const MAX_ARC_PIECES: f32 = 1024.0;
/// The shortest part of a curve that is cut any further.
const SHORTEST: f32 = 1.0e-4;

/// Where the pen is that draws the stroke, and which way it points: a line as
/// long as the stroke is wide, held at a right angle to the path.
#[derive(Clone, Copy)]
struct Pen {
    at: Point,
    normal: Point,
}

impl Pen {
    fn new(at: Point, along: Point) -> Self {
        let normal = Point::from_xy(-along.y, along.x);
        Self { at, normal }
    }

    /// The point of the pen that is `by` from its middle.
    fn point(self, by: f32) -> Point {
        moved(self.at, self.normal, by)
    }
}

/// How often half a width a mitre may be long. One that is not a number bevels
/// every corner.
pub(crate) fn miter_limit(stroke: &Stroke) -> f32 {
    if stroke.miter_limit.is_finite() {
        stroke.miter_limit
    } else {
        0.0
    }
}

/// The outline of `stroke` along `path`, to be filled by the non-zero rule: no
/// part of it goes round what it covers the other way than the rest does.
pub(crate) fn outline(path: &Path, stroke: &Stroke, scale: f32) -> Option<Path> {
    if !(stroke.width > 0.0 && stroke.width.is_finite()) {
        return None;
    }
    // A fifth of a pixel is close enough, but for arcs: a small round cap would
    // lose too much of its area.
    let (half, close) = (stroke.width / 2.0, 0.2 / scale);
    let mut outline = Outline {
        stroke,
        half,
        close,
        arc: 2.0 * (1.0 - close / 4.0 / half).max(0.0).acos(),
        turning: half.max(2.0 * close),
        out: PathBuilder::new(),
        dot: None,
        pens: None,
        sides: [Vec::new(), Vec::new()],
        fold: Vec::new(),
        fold_side: 0,
        fold_start: 0,
    };
    let (mut start, mut last) = (Point::zero(), Point::zero());
    for segment in path.segments() {
        last = match segment {
            PathSegment::MoveTo(to) => {
                outline.end(false);
                start = to;
                to
            }
            PathSegment::LineTo(to) => outline.line(last, to),
            PathSegment::QuadTo(a, to) => {
                let [first, second] = [last, to].map(|end| between([end, a], 2.0 / 3.0));
                outline.curve([last, first, second, to])
            }
            PathSegment::CubicTo(a, b, to) => outline.curve([last, a, b, to]),
            PathSegment::Close => {
                outline.line(last, start);
                outline.end(true);
                start
            }
        };
    }
    outline.end(false);
    outline.out.finish()
}

/// A curve with two control points.
struct Curve {
    points: [Point; 4],
    /// How far each point is from the one before it, and the same of those:
    /// the first and the second derivative but for a factor.
    steps: [Point; 3],
    turns: [Point; 2],
}

impl Curve {
    fn new(points: [Point; 4]) -> Self {
        let [a, b, c, d] = points;
        let steps = [b - a, c - b, d - c];
        Self {
            points,
            steps,
            turns: [steps[1] - steps[0], steps[2] - steps[1]],
        }
    }

    /// The pen at `t`, without a normal if the curve never leaves its point.
    fn pen(&self, t: f32) -> Pen {
        let mut along = between(self.steps, t);
        if !along.normalize() {
            // No direction at a cusp, nor at an end that is a control point as
            // well: it is that of the points beside it.
            let beside = if t < 0.5 { t + 1.0e-3 } else { t - 1.0e-3 };
            along = between(self.steps, beside);
            along.normalize();
        }
        Pen::new(between(self.points, t), along)
    }

    /// Where the parts of the curve end that bend one way only: at most three.
    fn bends(&self) -> [f32; 3] {
        // It bends by start * (1 - t)^2 + middle * t * (1 - t) + stop * t^2.
        let [a, b, c] = self.steps;
        let (start, middle, stop) = (a.cross(b), a.cross(c), b.cross(c));
        let root = (middle * middle - 4.0 * start * stop).sqrt();
        let sum = (middle + root.copysign(middle)) / -2.0;
        let [one, other] = [sum / (sum + stop), start / (start + sum)]
            .map(|t| if t > 0.0 && t < 1.0 { t } else { 1.0 });
        [one.min(other), one.max(other), 1.0]
    }

    /// How far the part from `start` to `stop` can be from a straight line,
    /// measured along `normal`: an eighth of the second derivative, which is
    /// greatest at one of the two.
    fn strays(&self, start: f32, stop: f32, normal: Point) -> f32 {
        let turn = |t: f32| between(self.turns, t).dot(normal).abs();
        turn(start).max(turn(stop)) * 0.75 * (stop - start) * (stop - start)
    }
}

struct Outline<'a> {
    stroke: &'a Stroke,
    half: f32,
    /// How far the outline may be from where it should be.
    close: f32,
    /// How far the pen may turn for its ends to go straight.
    arc: f32,
    /// How long half the pen is taken to be where it turns. One that is much
    /// thinner than a pixel has to turn too, or a tip would be cut off.
    turning: f32,
    out: PathBuilder,
    /// Where the path is if it was drawn and never left its point.
    dot: Option<Point>,
    /// The pen where this part of the path begins and where it is now.
    pens: Option<(Pen, Pen)>,
    /// What the two ends of the pen passed since, the one that its normal
    /// points to first.
    sides: [Vec<Point>; 2],
    /// Where the pen crossed the place it was at before, at each step through
    /// the bend that it is in.
    fold: Vec<Point>,
    /// The side of the pen that goes backwards there, and since which of its
    /// points.
    fold_side: usize,
    fold_start: usize,
}

impl Outline<'_> {
    /// Takes the pen along a line and returns its end.
    fn line(&mut self, from: Point, to: Point) -> Point {
        let mut along = to - from;
        if along.normalize() {
            self.turn(Pen::new(from, along));
            self.step(Pen::new(to, along));
        } else {
            self.dot = Some(to);
        }
        to
    }

    /// Takes the pen along the curve with these control points and returns its
    /// end.
    fn curve(&mut self, points: [Point; 4]) -> Point {
        let curve = Curve::new(points);
        let mut from = (0.0, curve.pen(0.0));
        if from.1.normal.is_zero() {
            self.dot = Some(points[3]);
            return points[3];
        }
        self.turn(from.1);
        // In a part that bends both ways the pen turns further than from the
        // one end of it to the other.
        for stop in curve.bends() {
            if stop > from.0 {
                let to = (stop, curve.pen(stop));
                self.bend(&curve, from, to);
                from = to;
            }
        }
        // Not what is computed for it, which may be a little beside it.
        points[3]
    }

    /// Takes the pen along a part of a curve, in steps that are short enough.
    fn bend(&mut self, curve: &Curve, (start, from): (f32, Pen), (stop, to): (f32, Pen)) {
        let middle = (start + stop) / 2.0;
        let half_way = curve.pen(middle);
        // How far the path can be from a straight line, and the ends of the pen
        // from theirs because it turns.
        let strays = curve.strays(start, stop, half_way.normal);
        let turn = 1.0 - (from.normal + to.normal).dot(half_way.normal) / 2.0;
        if strays + turn * self.turning <= self.close {
            self.step(to);
        } else if stop - start > SHORTEST {
            self.bend(curve, (start, from), (middle, half_way));
            self.bend(curve, (middle, half_way), (stop, to));
        } else {
            // As good as a cusp: the pen turns where it is.
            let angle = angle(from.normal, to.normal);
            for part in parts(angle, self.arc) {
                self.step(Pen {
                    at: moved(from.at, to.at - from.at, part),
                    normal: turned(from.normal, angle * part),
                });
            }
        }
    }

    /// Notes where the ends of the pen are.
    fn pass(&mut self, pen: Pen) {
        self.sides[0].push(pen.point(self.half));
        self.sides[1].push(pen.point(-self.half));
    }

    /// Moves the pen straight to `to` and turns it on the way.
    fn step(&mut self, to: Pen) {
        let Some((_, last)) = &mut self.pens else {
            return;
        };
        let from = std::mem::replace(last, to);
        let (step, turn) = (to.at - from.at, from.normal.cross(to.normal));
        // How far from the middle the pen crosses where it was.
        let (cross, crossed) = (step.cross(to.normal) / turn, step.cross(from.normal) / turn);
        if cross.abs().max(crossed.abs()) < self.half {
            let side = usize::from(turn < 0.0);
            if side != self.fold_side {
                self.end_fold();
            }
            if self.fold.is_empty() {
                self.fold_side = side;
                self.fold_start = self.sides[side].len() - 1;
            }
            self.fold.push(from.point(cross));
        } else {
            self.end_fold();
        }
        self.pass(to);
    }

    /// Ends the bend that the pen is in, if there is one.
    ///
    /// Where the path bends in less room than the pen has on that side, the
    /// pen crosses where it was, and passes over what is beyond that backwards.
    /// The outline goes round this the other way, which would take it from what
    /// the rest covers. So it goes round it twice more, the right way.
    fn end_fold(&mut self) {
        if self.fold.is_empty() {
            return;
        }
        let side = &mut self.sides[self.fold_side];
        let ends = side.split_off(self.fold_start);
        side.push(ends[0]);
        side.extend(&self.fold);
        side.extend(ends.iter().rev());
        side.append(&mut self.fold);
        side.push(ends[ends.len() - 1]);
    }

    /// Turns the pen to `to` where it is and joins the outside of the corner,
    /// or begins there.
    fn turn(&mut self, to: Pen) {
        let Some((_, last)) = &mut self.pens else {
            self.pens = Some((to, to));
            return self.pass(to);
        };
        let (at, from) = (to.at, last.normal);
        if (to.normal - from).length() * self.turning < self.close {
            // Not a corner to speak of: it turns on its way from here.
            return;
        }
        *last = to;
        let angle = angle(from, to.normal);
        self.end_fold();
        let (inside, outside, half) = if angle > 0.0 {
            (0, 1, -self.half)
        } else {
            (1, 0, self.half)
        };
        // Through the corner itself: the lines may be too short to meet.
        self.sides[inside].push(at);
        let side = &mut self.sides[outside];
        match self.stroke.join {
            Join::Round => {
                for part in parts(angle, self.arc) {
                    side.push(moved(at, turned(from, angle * part), half));
                }
            }
            Join::Bevel => {}
            // The mitre is 1 / cos(angle / 2) half widths long.
            _ => {
                let cosine = (angle / 2.0).cos();
                if cosine * miter_limit(self.stroke) >= 1.0 {
                    side.push(moved(at, turned(from, angle / 2.0), half / cosine));
                }
            }
        }
        self.pass(to);
    }

    /// Ends this part of the path, with a corner where it began if it is
    /// `closed`, or with caps.
    fn end(&mut self, closed: bool) {
        let dot = self.dot.take();
        if self.pens.is_none()
            && let Some(at) = dot
        {
            // A cap at each end of a line of no length, which lies level.
            self.turn(Pen {
                at,
                normal: Point::from_xy(0.0, 1.0),
            });
        } else if closed && let Some((first, _)) = self.pens {
            self.turn(first);
            self.end_fold();
            let [there, back] = &mut self.sides;
            area(&mut self.out, there.drain(..));
            area(&mut self.out, back.drain(..).rev());
            self.pens = None;
            return;
        }
        let Some((first, last)) = self.pens.take() else {
            return;
        };
        self.end_fold();
        self.cap(last, self.half);
        let [there, back] = &mut self.sides;
        there.extend(back.drain(..).rev());
        self.cap(first, -self.half);
        area(&mut self.out, self.sides[0].drain(..));
    }

    /// Goes round the end of the stroke, from the point of the pen that is
    /// `half` from its middle to the one across.
    fn cap(&mut self, pen: Pen, half: f32) {
        let side = &mut self.sides[0];
        match self.stroke.cap {
            Cap::Round => {
                let half_way_round = -std::f32::consts::PI;
                for part in parts(half_way_round, self.arc) {
                    let normal = turned(pen.normal, half_way_round * part);
                    side.push(moved(pen.at, normal, half));
                }
            }
            Cap::Square => {
                let ahead = Point::from_xy(pen.normal.y, -pen.normal.x);
                side.extend([half, -half].map(|by| moved(pen.point(by), ahead, half)));
            }
            _ => {}
        }
    }
}

/// Adds what the points go round to `out`.
fn area(out: &mut PathBuilder, mut points: impl Iterator<Item = Point>) {
    let Some(first) = points.next() else {
        return;
    };
    out.move_to(first.x, first.y);
    for point in points {
        out.line_to(point.x, point.y);
    }
    out.close();
}

/// Parts of `angle` that are at most `arc` each, as how much of it has been
/// turned after each of them: the last one is 1.
fn parts(angle: f32, arc: f32) -> impl Iterator<Item = f32> {
    let count = (angle.abs() / arc).ceil().clamp(1.0, MAX_ARC_PIECES);
    (1..=count as u32).map(move |part| part as f32 / count)
}

/// The angle that turns the unit vector `from` to `to`.
fn angle(from: Point, to: Point) -> f32 {
    from.cross(to).atan2(from.dot(to))
}

/// The vector `v` turned by `angle`.
fn turned(v: Point, angle: f32) -> Point {
    let (sin, cos) = angle.sin_cos();
    Point::from_xy(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
}

fn moved(at: Point, way: Point, by: f32) -> Point {
    Point::from_xy(at.x + way.x * by, at.y + way.y * by)
}

/// The point at `t` of the curve with these control points.
fn between<const COUNT: usize>(mut points: [Point; COUNT], t: f32) -> Point {
    for count in (1..COUNT).rev() {
        for index in 0..count {
            points[index] = moved(points[index], points[index + 1] - points[index], t);
        }
    }
    points[0]
}
