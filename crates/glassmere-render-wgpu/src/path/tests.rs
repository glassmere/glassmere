//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::*;
use glassmere_scene::Dash;

fn square(size: f32) -> Path {
    let mut path = Path::new();
    path.move_to(Point { x: 0.0, y: 0.0 })
        .line_to(Point { x: size, y: 0.0 })
        .line_to(Point { x: size, y: size })
        .line_to(Point { x: 0.0, y: size })
        .close();
    path
}

fn everywhere() -> Rect {
    Rect {
        x: -1.0e6,
        y: -1.0e6,
        width: 2.0e6,
        height: 2.0e6,
    }
}

fn solid(width: f32) -> Stroke {
    Stroke {
        width,
        ..Stroke::default()
    }
}

fn stroked(path: &Path, stroke: &Stroke) -> f32 {
    let mut corners = Vec::new();
    super::stroke(path, stroke, everywhere(), 1.0, &mut corners);
    covered(&corners)
}

/// A stop whose direction does not matter.
fn stop(at: Point) -> Stop {
    Stop {
        at,
        normals: [Point::default(); 2],
    }
}

fn line(length: f32) -> Path {
    let mut line = Path::new();
    line.move_to(Point { x: 0.0, y: 0.0 })
        .line_to(Point { x: length, y: 0.0 });
    line
}

/// The area the triangles cover, each weighed by its mean coverage.
fn covered(corners: &[Corner]) -> f32 {
    corners
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[(a, ca), (b, cb), (c, cc)]| {
            let area = ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)).abs() / 2.0;
            area * (ca + cb + cc) / 3.0
        })
        .sum()
}

#[test]
fn a_filled_square_covers_its_area_either_way_round() {
    for path in [square(10.0), {
        let mut back = Path::new();
        back.move_to(Point { x: 0.0, y: 0.0 })
            .line_to(Point { x: 0.0, y: 10.0 })
            .line_to(Point { x: 10.0, y: 10.0 })
            .line_to(Point { x: 10.0, y: 0.0 })
            .close();
        back
    }] {
        let mut corners = Vec::new();
        fill(&path, FillRule::NonZero, 1.0, &mut corners);
        // The fringe's corners overlap a little, outside the square.
        let area = covered(&corners);
        assert!((area - 100.0).abs() < 0.5, "{area}");
    }
}

#[test]
fn a_ring_wound_the_other_way_inside_cuts_a_hole() {
    let mut path = square(10.0);
    path.move_to(Point { x: 3.0, y: 3.0 })
        .line_to(Point { x: 3.0, y: 7.0 })
        .line_to(Point { x: 7.0, y: 7.0 })
        .line_to(Point { x: 7.0, y: 3.0 })
        .close();
    let mut corners = Vec::new();
    fill(&path, FillRule::NonZero, 1.0, &mut corners);
    let area = covered(&corners);
    assert!((area - 84.0).abs() < 0.5, "{area}");
}

#[test]
fn a_stroke_covers_its_width_along_its_length() {
    let mut line = Path::new();
    line.move_to(Point { x: 0.0, y: 0.0 })
        .line_to(Point { x: 20.0, y: 0.0 });
    let mut corners = Vec::new();
    assert_eq!(
        stroke(&line, &solid(4.0), everywhere(), 1.0, &mut corners),
        1.0
    );
    let area = covered(&corners);
    assert!((area - 80.0).abs() < 0.5, "{area}");

    // A closed square's outline is a band, with mitred corners.
    let mut corners = Vec::new();
    stroke(&square(10.0), &solid(2.0), everywhere(), 1.0, &mut corners);
    let area = covered(&corners);
    assert!((area - (144.0 - 64.0)).abs() < 1.0, "{area}");

    // Thinner than a pixel: a pixel wide and fainter.
    let mut corners = Vec::new();
    assert_eq!(
        stroke(&line, &solid(0.5), everywhere(), 1.0, &mut corners),
        0.5
    );
}

#[test]
fn caps_extend_an_open_stroke_by_their_shape() {
    let area = |cap| stroked(&line(20.0), &Stroke { cap, ..solid(4.0) });
    assert!((area(Cap::Butt) - 80.0).abs() < 0.5);
    assert!((area(Cap::Square) - 96.0).abs() < 0.5);
    // Two half circles of radius 2.
    let round = area(Cap::Round);
    assert!(
        (round - (80.0 + 4.0 * std::f32::consts::PI)).abs() < 1.2,
        "{round}"
    );
}

#[test]
fn joins_shape_the_outer_corner() {
    let area = |join| stroked(&square(10.0), &Stroke { join, ..solid(2.0) });
    // Each outer corner is a unit square mitred, half of one bevelled
    // and a quarter circle rounded.
    assert!((area(Join::Miter) - 80.0).abs() < 1.0);
    assert!((area(Join::Bevel) - 78.0).abs() < 1.0);
    let round = area(Join::Round);
    assert!(
        (round - (80.0 - 4.0 * (1.0 - std::f32::consts::FRAC_PI_4))).abs() < 1.0,
        "{round}"
    );
}

#[test]
fn a_miter_past_its_limit_is_bevelled() {
    let mut spike = Path::new();
    spike
        .move_to(Point { x: 0.0, y: 0.0 })
        .line_to(Point { x: 20.0, y: 0.0 })
        .line_to(Point { x: 0.0, y: 2.0 });
    let area = |miter_limit| {
        stroked(
            &spike,
            &Stroke {
                miter_limit,
                ..solid(2.0)
            },
        )
    };
    assert!(area(100.0) > area(4.0) + 5.0);
    // Past the limit it is the bevel exactly, not a rounded or clipped corner.
    let bevel = stroked(
        &spike,
        &Stroke {
            join: Join::Bevel,
            ..solid(2.0)
        },
    );
    assert!(
        (area(4.0) - bevel).abs() < 0.01,
        "{} against {bevel}",
        area(4.0)
    );
}

#[test]
fn a_dash_draws_the_pattern_along_the_stroke() {
    let dashed = |lengths: Vec<f32>, offset| {
        stroked(
            &line(20.0),
            &Stroke {
                dash: Some(Dash { lengths, offset }),
                ..solid(2.0)
            },
        )
    };
    // Three dashes of four.
    // The fringes of the ends overlap a little.
    assert!((dashed(vec![4.0, 4.0], 0.0) - 24.0).abs() < 1.5);
    // Starting two in: 0 to 2, 6 to 10 and 14 to 18.
    assert!((dashed(vec![4.0, 4.0], 2.0) - 20.0).abs() < 1.5);
    // An odd pattern repeats, and a bad one is solid.
    assert!((dashed(vec![4.0], 0.0) - 24.0).abs() < 1.5);
    assert!((dashed(vec![-1.0, 4.0], 0.0) - 40.0).abs() < 0.5);
}

#[test]
fn a_closed_dash_joins_where_the_ring_starts() {
    let lines = dashed(
        polylines(&square(10.0), 1.0, 1.0),
        &[15.0, 5.0],
        0.0,
        Cap::Butt,
        1.0,
    );
    // 40 long: dashes 0 to 15 and 20 to 35, and the 5 left over runs
    // on into the first.
    let lengths: Vec<usize> = lines.iter().map(|(points, _)| points.len()).collect();
    assert_eq!(lines.len(), 2, "{lengths:?}");
    assert!(lines.iter().all(|(_, closed)| !closed));
}

#[test]
fn a_dot_shows_only_where_the_pattern_starts_drawn() {
    let dot = vec![(vec![stop(Point { x: 1.0, y: 1.0 }); 2], false)];
    let kept = |offset| super::dashed(dot.clone(), &[8.0, 8.0], offset, Cap::Round, 1.0).len();
    assert_eq!((kept(0.0), kept(8.0), kept(-8.0), kept(16.0)), (1, 0, 0, 1));
}

#[test]
fn a_dash_of_no_length_is_a_dot_with_round_caps() {
    let dots = Stroke {
        cap: Cap::Round,
        dash: Some(Dash::new([0.0, 5.0])),
        ..solid(2.0)
    };
    // Four dots on a line 20 long, each a circle of radius 1.
    let area = stroked(&line(20.0), &dots);
    assert!((area - 4.0 * std::f32::consts::PI).abs() < 1.0, "{area}");
}

/// A square ring from `low` to `high`, wound the other way when `reversed`.
fn ring(path: &mut Path, low: f32, high: f32, reversed: bool) {
    let corners = [(low, low), (high, low), (high, high), (low, high)];
    let order: [usize; 4] = if reversed { [0, 3, 2, 1] } else { [0, 1, 2, 3] };
    for (step, &corner) in order.iter().enumerate() {
        let at = Point {
            x: corners[corner].0,
            y: corners[corner].1,
        };
        if step == 0 {
            path.move_to(at);
        } else {
            path.line_to(at);
        }
    }
    path.close();
}

#[test]
fn even_odd_cuts_a_hole_whichever_way_the_rings_wind() {
    // The outer ring winds +1 or -1: a reversed one is the negative odd case.
    for (outer_reversed, inner_reversed) in
        [(false, false), (false, true), (true, false), (true, true)]
    {
        let mut path = Path::new();
        ring(&mut path, 0.0, 10.0, outer_reversed);
        ring(&mut path, 2.0, 8.0, inner_reversed);
        let corners = |rule| {
            let mut corners = Vec::new();
            fill(&path, rule, 1.0, &mut corners);
            corners
        };
        let case = format!("outer reversed {outer_reversed}, inner reversed {inner_reversed}");
        let even_odd = corners(FillRule::EvenOdd);
        assert!((covered(&even_odd) - 64.0).abs() < 0.5, "{case}");
        // The area alone cannot tell a soft edge from a hard one: the
        // fringe is the faint corners outside the shape, around the square
        // and inside the hole.
        let faint = |inside: fn(Point) -> bool| {
            even_odd
                .iter()
                .any(|&(at, coverage)| coverage == 0.0 && inside(at))
        };
        assert!(
            faint(|at| at.x > 10.0),
            "no fringe round the square, {case}"
        );
        assert!(
            faint(|at| at.x > 2.0 && at.x < 8.0 && at.y > 2.0 && at.y < 8.0),
            "no fringe in the hole, {case}"
        );
        // Non-zero only cuts the hole when the rings oppose each other.
        let nonzero = if outer_reversed == inner_reversed {
            100.0
        } else {
            64.0
        };
        assert!(
            (covered(&corners(FillRule::NonZero)) - nonzero).abs() < 0.5,
            "{case}"
        );
    }
}

fn dashes(lengths: Vec<f32>, offset: f32, cap: Cap) -> Stroke {
    Stroke {
        cap,
        dash: Some(Dash { lengths, offset }),
        ..solid(2.0)
    }
}

#[test]
fn a_point_that_is_not_a_number_ends_the_dashing_instead_of_hanging() {
    let mut path = Path::new();
    path.move_to(Point { x: 0.0, y: 0.0 })
        .line_to(Point {
            x: f32::NAN,
            y: 5.0,
        })
        .line_to(Point { x: 20.0, y: 0.0 });
    let mut corners = Vec::new();
    let dashed = dashes(vec![2.0, 2.0], 0.0, Cap::Butt);
    super::stroke(&path, &dashed, everywhere(), 1.0, &mut corners);
    // Finite points, a length that is not.
    let overflowing = vec![(
        [0.0, 3.0e38, -3.0e38]
            .map(|x| stop(Point { x, y: 0.0 }))
            .to_vec(),
        false,
    )];
    let kept = super::dashed(overflowing, &[2.0, 2.0], 0.0, Cap::Butt, 1.0);
    assert_eq!(kept.len(), 1);
}

#[test]
fn more_dashes_than_the_most_draw_solid_and_quickly() {
    let started = std::time::Instant::now();
    let mut corners = Vec::new();
    let dashed = dashes(vec![1.0, 1.0], 0.0, Cap::Butt);
    super::stroke(&line(20_000.0), &dashed, everywhere(), 1.0, &mut corners);
    assert!(corners.len() < 100, "{}", corners.len());
    let area = covered(&corners);
    assert!((area - 40_000.0).abs() < 10.0, "{area}");
    assert!(started.elapsed() < std::time::Duration::from_secs(2));

    // Sub-pixel dashes on a short line are past the most as well.
    let whole = stroked(&line(100.0), &solid(2.0));
    let fine = stroked(&line(100.0), &dashes(vec![0.01, 0.01], 0.0, Cap::Butt));
    assert!((whole - fine).abs() < 0.5);
}

#[test]
fn the_most_dashes_still_tessellate_in_reasonable_time() {
    let started = std::time::Instant::now();
    let mut corners = Vec::new();
    let dashed = dashes(vec![1.0, 1.0], 0.0, Cap::Butt);
    let long = line((Dash::MAX_COUNT * 2) as f32);
    super::stroke(&long, &dashed, everywhere(), 1.0, &mut corners);
    assert!(corners.len() > 1000);
    let elapsed = started.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn dashes_out_of_view_are_not_tessellated() {
    let view = Rect {
        x: 0.0,
        y: -5.0,
        width: 100.0,
        height: 10.0,
    };
    let dashed = dashes(vec![1.0, 1.0], 0.0, Cap::Butt);
    let mut seen = Vec::new();
    super::stroke(&line(4000.0), &dashed, view, 1.0, &mut seen);
    let mut all = Vec::new();
    super::stroke(&line(4000.0), &dashed, everywhere(), 1.0, &mut all);
    assert!(seen.len() * 10 < all.len());
    assert!(!seen.is_empty());
}

#[test]
fn a_dash_of_no_length_draws_only_where_the_caps_do() {
    let area = |cap| stroked(&line(20.0), &dashes(vec![0.0, 5.0], 0.0, cap));
    assert_eq!(area(Cap::Butt), 0.0);
    assert!(area(Cap::Round) > 10.0);
    assert!(area(Cap::Square) > 10.0);
}

#[test]
fn dashes_shorter_than_a_pixel_keep_their_share_of_ink() {
    // Four of every ten lengths drawn, two wide.
    let area = stroked(&line(10.0), &dashes(vec![0.4, 0.6], 0.0, Cap::Butt));
    // The fringes of the stretched dashes overlap a little; the renderers
    // are compared by pixels in compare_gpu.
    assert!((area - 8.0).abs() < 2.0, "{area}");
}

#[test]
fn a_stroke_that_goes_nowhere_is_a_dot_where_the_caps_draw_one() {
    let mut point = Path::new();
    point
        .move_to(Point { x: 5.0, y: 5.0 })
        .line_to(Point { x: 5.0, y: 5.0 });
    let capped = |cap| Stroke { cap, ..solid(4.0) };
    assert_eq!(stroked(&point, &capped(Cap::Butt)), 0.0);
    let round = stroked(&point, &capped(Cap::Round));
    assert!((round - 4.0 * std::f32::consts::PI).abs() < 1.5, "{round}");
    let square = stroked(&point, &capped(Cap::Square));
    assert!((square - 16.0).abs() < 1.0, "{square}");
    let mut lone = Path::new();
    lone.move_to(Point { x: 5.0, y: 5.0 });
    assert_eq!(stroked(&lone, &capped(Cap::Round)), 0.0);
    let mut closed = Path::new();
    closed.move_to(Point { x: 5.0, y: 5.0 }).close();
    assert!(stroked(&closed, &capped(Cap::Round)) > 10.0);
}

#[test]
fn a_closed_line_is_joined_at_both_ends_and_not_capped() {
    let mut path = line(10.0);
    path.close();
    let area = |join, cap| {
        stroked(
            &path,
            &Stroke {
                join,
                cap,
                ..solid(2.0)
            },
        )
    };
    // Round joins make a capsule whatever the caps say.
    let capsule = 20.0 + std::f32::consts::PI;
    assert!((area(Join::Round, Cap::Butt) - capsule).abs() < 1.0);
    assert!((area(Join::Round, Cap::Square) - capsule).abs() < 1.0);
    // Bevelled, there is nothing past the ends.
    let bevel = area(Join::Bevel, Cap::Round);
    assert!((bevel - 20.0).abs() < 1.5, "{bevel}");
}

#[test]
fn an_arc_around_a_huge_radius_is_a_bounded_number_of_pieces() {
    let pi = std::f32::consts::PI;
    assert_eq!(arc_pieces(1.0e30, pi, 1.0), MAX_ARC_PIECES);
    assert_eq!(arc_pieces(f32::NAN, pi, 1.0), 1);
}

#[test]
fn the_reach_of_a_stroke_is_always_a_number() {
    let reach = |width, miter_limit| {
        let stroke = Stroke {
            width,
            miter_limit,
            ..Stroke::default()
        };
        super::reach(&stroke, 0.0)
    };
    assert_eq!(reach(0.0, f32::INFINITY), 0.0);
    assert_eq!(reach(2.0, f32::NAN), 2.0);
    assert_eq!(reach(2.0, 4.0), 8.0);
    assert_eq!(reach(2.0, 0.5), 2.0);
}

#[test]
fn a_dash_offset_wraps_the_pattern_either_way() {
    let area = |offset| stroked(&line(20.0), &dashes(vec![4.0, 4.0], offset, Cap::Butt));
    let base = area(2.0);
    for offset in [-6.0, 10.0, 802.0, -806.0] {
        let wrapped = area(offset);
        assert!((wrapped - base).abs() < 1.0, "{offset}: {wrapped} / {base}");
    }
}

/// How much of the pixel at `point` the triangles cover, where they overlap
/// added up as blending them one over the other would.
fn coverage_at(corners: &[Corner], point: Point) -> f32 {
    let mut clear = 1.0;
    // Twice the area, in `f64`: in `f32` a triangle thin as a hair has points
    // far away from it inside.
    let area = |[a, b, c]: [Point; 3]| {
        let [a, b, c] = [a, b, c].map(|at| (f64::from(at.x), f64::from(at.y)));
        (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1)
    };
    for &[(a, ca), (b, cb), (c, cc)] in corners.as_chunks::<3>().0 {
        // Most are elsewhere.
        if point.x < a.x.min(b.x).min(c.x) || point.x > a.x.max(b.x).max(c.x) {
            continue;
        }
        let whole = area([a, b, c]);
        if whole == 0.0 {
            continue;
        }
        let [wa, wb, wc] =
            [[point, b, c], [a, point, c], [a, b, point]].map(|part| (area(part) / whole) as f32);
        if wa >= 0.0 && wb >= 0.0 && wc >= 0.0 {
            clear *= 1.0 - (wa * ca + wb * cb + wc * cc);
        }
    }
    1.0 - clear
}

#[test]
fn a_self_crossing_star_is_anti_aliased_along_its_whole_outline() {
    use std::f32::consts::PI;
    // A pentagram drawn as one ring whose edges cross: the outline is the
    // ten-sided star around it, and under even-odd the pentagon inside.
    let (radius, inner) = (32.0, 32.0 * (0.4 * PI).cos() / (0.2 * PI).cos());
    let at = |reach: f32, angle: f32| Point {
        x: reach * angle.sin(),
        y: -reach * angle.cos(),
    };
    let mut star = Path::new();
    star.move_to(at(radius, 0.0));
    for point in 1..5 {
        star.line_to(at(radius, 0.8 * PI * point as f32));
    }
    star.close();
    let outline: Vec<Point> = (0..10)
        .map(|index| {
            let reach = if index % 2 == 0 { radius } else { inner };
            at(reach, 0.2 * PI * index as f32)
        })
        .collect();
    let hole: Vec<Point> = (0..5)
        .map(|index| at(inner, 0.2 * PI * (2 * index + 1) as f32))
        .collect();
    let middles = |ring: &[Point]| -> Vec<Point> {
        (0..ring.len())
            .flat_map(|index| {
                let (a, b) = (ring[index], ring[(index + 1) % ring.len()]);
                // Nudged off the diagonals the triangles share.
                [0.3, 0.5, 0.7].map(|t| Point {
                    x: a.x + (b.x - a.x) * t + 0.001,
                    y: a.y + (b.y - a.y) * t + 0.002,
                })
            })
            .collect()
    };
    for rule in [FillRule::NonZero, FillRule::EvenOdd] {
        let mut corners = Vec::new();
        fill(&star, rule, 1.0, &mut corners);
        let mut edges = middles(&outline);
        if rule == FillRule::EvenOdd {
            edges.extend(middles(&hole));
        }
        for point in edges {
            let coverage = coverage_at(&corners, point);
            assert!(
                (coverage - 0.5).abs() < 0.15,
                "{rule:?}: {coverage} on the outline at {point:?}"
            );
        }
    }
}

#[test]
fn two_lines_crossing_in_one_path_are_both_drawn_whole() {
    let at = |x: f32, y: f32| Point { x, y };
    let mut cross = Path::new();
    cross
        .move_to(at(0.0, 0.0))
        .line_to(at(10.0, 10.0))
        .move_to(at(10.0, 0.0))
        .line_to(at(0.0, 10.0));
    let mut alone = Path::new();
    alone.move_to(at(0.0, 0.0)).line_to(at(10.0, 10.0));
    let alone = stroked(&alone, &solid(1.0));
    let area = stroked(&cross, &solid(1.0));
    // Each line on its own covers `alone`; they share a square one wide.
    assert!(
        (area - (2.0 * alone - 1.0)).abs() < 2.0,
        "{area} of two lines of {alone}"
    );
}

#[test]
fn coordinates_near_the_limit_of_f32_neither_panic_nor_give_a_corner_nowhere() {
    for data in [
        "M0 0 L3e38 3e38 L-3e38 3e38 z",
        "M-3e38 -3e38 C3e38 3e38 -3e38 3e38 3e38 -3e38z",
        "M10 10 Q3e38 3e38 20 20 T30 30z",
        "M5 5 L20 5 l3e38 0 l3e38 0 L20 20z",
    ] {
        let path = Path::from_svg_data(data).expect("path data");
        let mut out = Vec::new();
        fill(&path, FillRule::NonZero, 1.0, &mut out);
        for dash in [None, Some(Dash::new(vec![3.0, 2.0]))] {
            let mut line = solid(3.0);
            line.dash = dash;
            stroke(&path, &line, everywhere(), 1.0, &mut out);
        }
        let nowhere = |(at, _): &Corner| !(at.x.is_finite() && at.y.is_finite());
        assert!(!out.iter().any(nowhere), "{data}");
    }
}

/// Curves that turn back within the width of a wide stroke, each with its tip
/// at (50, 75) and pointing down: a cusp, a hairpin and a curve along a line,
/// which is cut into 19 pieces, so that the one with the tip has no length.
fn curves_that_turn_back() -> [Path; 3] {
    let at = |x: f32, y: f32| Point { x, y };
    let mut curves = [Path::new(), Path::new(), Path::new()];
    curves[0]
        .move_to(at(0.0, 0.0))
        .cubic_to(at(100.0, 100.0), at(0.0, 100.0), at(100.0, 0.0));
    curves[1]
        .move_to(at(48.0, 0.0))
        .quad_to(at(50.0, 150.0), at(52.0, 0.0));
    curves[2]
        .move_to(at(50.0, 4.0))
        .quad_to(at(50.0, 146.0), at(50.0, 4.0));
    curves
}

#[test]
fn a_curve_that_turns_back_has_a_round_tip_whatever_the_joins() {
    for (number, path) in curves_that_turn_back().iter().enumerate() {
        for join in [Join::Miter, Join::Round, Join::Bevel] {
            for dash in [None, Some(Dash::new([500.0, 1.0]))] {
                let stroke = Stroke {
                    join,
                    miter_limit: 100.0,
                    dash,
                    ..solid(20.0)
                };
                let mut corners = Vec::new();
                super::stroke(path, &stroke, everywhere(), 1.0, &mut corners);
                // Around the tip, a pixel inside the circle and one outside.
                for degrees in [30.0f32, 60.0, 90.0, 120.0, 150.0] {
                    let (sin, cos) = degrees.to_radians().sin_cos();
                    let covered = [9.0, 11.0].map(|away| {
                        let (x, y) = (50.0 + away * cos, 75.0 + away * sin);
                        coverage_at(&corners, Point { x, y })
                    });
                    assert!(
                        covered[0] > 0.95 && covered[1] < 0.05,
                        "curve {number}, {stroke:?}: {covered:?} at {degrees}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_corner_between_two_curves_has_the_join_of_the_stroke() {
    let at = |x: f32, y: f32| Point { x, y };
    let mut path = Path::new();
    path.move_to(at(0.0, 0.0))
        .quad_to(at(10.0, 0.0), at(20.0, 0.0))
        .quad_to(at(20.0, 10.0), at(20.0, 20.0));
    // Outside the corner, 7.5 and 5.4 away from it of the 10 half the width is.
    for (join, expected) in [
        (Join::Miter, [1.0, 1.0]),
        (Join::Round, [0.0, 1.0]),
        (Join::Bevel, [0.0, 0.0]),
    ] {
        let mut corners = Vec::new();
        let stroke = Stroke {
            join,
            ..solid(20.0)
        };
        super::stroke(&path, &stroke, everywhere(), 1.0, &mut corners);
        let covered = [9.0, 6.3].map(|out| coverage_at(&corners, at(20.0 + out, -out)));
        assert!(
            covered[0] - expected[0] < 0.05
                && expected[0] - covered[0] < 0.05
                && covered[1] - expected[1] < 0.05
                && expected[1] - covered[1] < 0.05,
            "{join:?}: {covered:?}"
        );
    }
}

#[test]
fn a_dash_under_a_pixel_long_has_the_join_of_a_corner_in_it() {
    let at = |x: f32, y: f32| Point { x, y };
    let mut path = Path::new();
    path.move_to(at(0.0, 0.0))
        .line_to(at(20.0, 0.0))
        .line_to(at(20.0, 20.0));
    let stroke = Stroke {
        // From 19.7 to 20.3 along the path, and nothing else.
        dash: Some(Dash {
            lengths: vec![0.6, 100.0],
            offset: -19.7,
        }),
        ..solid(20.0)
    };
    let mut corners = Vec::new();
    super::stroke(&path, &stroke, everywhere(), 1.0, &mut corners);
    for out in [2.0, 5.0, 9.0] {
        let covered = coverage_at(&corners, at(20.0 + out, -out));
        assert!(covered > 0.95, "{covered} at {out}");
    }
    for (x, y) in [(20.0 + 11.0, -5.0), (10.0, -5.0), (25.0, 10.0), (15.0, 5.0)] {
        let covered = coverage_at(&corners, at(x, y));
        assert!(covered < 0.05, "{covered} at {x}, {y}");
    }
    // Beside the half of it before the corner there is that much of a pixel.
    let covered = coverage_at(&corners, at(19.7, 5.0));
    assert!((covered - 0.3).abs() < 0.05, "{covered}");
}

#[test]
fn an_open_line_that_ends_where_it_began_has_its_last_side() {
    let at = |x: f32, y: f32| Point { x, y };
    let mut path = Path::new();
    path.move_to(at(0.0, 0.0))
        .line_to(at(40.0, 0.0))
        .line_to(at(40.0, 40.0))
        .line_to(at(0.0, 40.0))
        .line_to(at(0.0, 0.0));
    let mut corners = Vec::new();
    super::stroke(&path, &solid(4.0), everywhere(), 1.0, &mut corners);
    let covered = coverage_at(&corners, at(0.0, 20.0));
    assert!(covered > 0.95, "{covered}");
    // It has two ends there, not a corner.
    let covered = coverage_at(&corners, at(-1.0, -1.0));
    assert!(covered < 0.05, "{covered}");
}

/// A quarter of a circle of radius 50 around (60, 60), from its left to its top.
fn quarter() -> Path {
    let mut path = Path::new();
    path.move_to(Point { x: 10.0, y: 60.0 }).arc_to(
        (50.0, 50.0),
        0.0,
        false,
        true,
        Point { x: 60.0, y: 10.0 },
    );
    path
}

#[test]
fn a_curve_ends_square_to_itself_and_so_do_its_dashes() {
    let at = |x: f32, y: f32| Point { x, y };
    // The angle its end is at, seen from the middle, whole and as a dash.
    for (dash, degrees) in [(None, 90.0f32), (Some(40.0), 40.0f32.to_degrees() / 50.0)] {
        let stroke = Stroke {
            dash: dash.map(|length| Dash::new([length, 500.0])),
            ..solid(20.0)
        };
        let mut corners = Vec::new();
        super::stroke(&quarter(), &stroke, everywhere(), 1.0, &mut corners);
        let (sin, cos) = degrees.to_radians().sin_cos();
        for radius in [41.5, 50.0, 58.5] {
            let covered = [-0.7, 0.7].map(|past| {
                let (x, y) = (
                    60.0 - radius * cos + past * sin,
                    60.0 - radius * sin - past * cos,
                );
                coverage_at(&corners, at(x, y))
            });
            assert!(
                covered[0] > 0.95 && covered[1] < 0.05,
                "{dash:?}: {covered:?} at {radius}"
            );
            let start = [59.3, 60.7].map(|y| coverage_at(&corners, at(60.0 - radius, y)));
            assert!(start[0] > 0.95 && start[1] < 0.05, "{start:?} at {radius}");
        }
    }
}

#[test]
fn a_dash_of_no_length_is_a_square_along_the_curve() {
    let stroke = Stroke {
        cap: Cap::Square,
        dash: Some(Dash {
            lengths: vec![0.0, 500.0],
            offset: 0.0,
        }),
        ..solid(20.0)
    };
    let mut corners = Vec::new();
    super::stroke(&quarter(), &stroke, everywhere(), 1.0, &mut corners);
    // The curve begins at (10, 60), going straight up.
    for (x, y) in [(0.7, 50.7), (19.3, 50.7), (0.7, 69.3), (19.3, 69.3)] {
        let covered = coverage_at(&corners, Point { x, y });
        assert!(covered > 0.95, "{covered} at {x}, {y}");
    }
    let mut diagonal = Path::new();
    diagonal
        .move_to(Point { x: 50.0, y: 50.0 })
        .line_to(Point { x: 90.0, y: 90.0 });
    corners.clear();
    super::stroke(&diagonal, &stroke, everywhere(), 1.0, &mut corners);
    // Half its diagonal is 14.1.
    for (x, expected) in [(37.0, 1.0), (63.0, 1.0), (35.0, 0.0), (65.0, 0.0)] {
        let covered: f32 = coverage_at(&corners, Point { x, y: 50.0 });
        assert!((covered - expected).abs() < 0.05, "{covered} at {x}");
    }
}

#[test]
fn a_dash_over_a_corner_turns_wherever_it_begins() {
    let at = |x: f32, y: f32| Point { x, y };
    let mut path = Path::new();
    path.move_to(at(0.0, 0.0))
        .line_to(at(15.7, 0.0))
        .line_to(at(15.7, 40.0));
    // What is left of the first line, added to where the dash begins, is not
    // always as long as the line in an `f32`.
    for begins in (1..100).map(|sevenths| sevenths as f32 / 7.0) {
        let stroke = Stroke {
            join: Join::Round,
            dash: Some(Dash {
                lengths: vec![30.0, begins],
                offset: 30.0,
            }),
            ..solid(20.0)
        };
        let mut corners = Vec::new();
        super::stroke(&path, &stroke, everywhere(), 1.0, &mut corners);
        let covered = coverage_at(&corners, at(15.7 + 6.0, -6.0));
        assert!(covered > 0.95, "{covered} from {begins}");
    }
}

#[test]
fn a_dash_that_begins_just_before_a_corner_is_square_to_where_it_goes() {
    let at = |x: f32, y: f32| Point { x, y };
    let mut path = Path::new();
    path.move_to(at(1000.0, 1050.0))
        .line_to(at(1050.0, 1050.0))
        .line_to(at(1050.0, 1100.0));
    let stroke = Stroke {
        // From 49.99999 along the path, which is the corner to an `f32`.
        dash: Some(Dash::new([10.0, 39.99999])),
        ..solid(20.0)
    };
    let mut corners = Vec::new();
    super::stroke(&path, &stroke, everywhere(), 1.0, &mut corners);
    for x in [1041.0, 1050.0, 1059.0] {
        let covered = [1049.3, 1050.7, 1059.3, 1060.7].map(|y| coverage_at(&corners, at(x, y)));
        assert!(
            covered[0].max(covered[3]) < 0.05 && covered[1].min(covered[2]) > 0.95,
            "{covered:?} at {x}"
        );
    }
}

#[test]
fn a_tight_tip_is_round_with_a_point_of_the_path_on_it() {
    let at = |x: f32, y: f32| Point { x, y };
    let mut path = Path::new();
    path.move_to(at(28.0, 0.0))
        .quad_to(at(29.0, 44.0), at(32.0, 44.0))
        .quad_to(at(35.0, 44.0), at(36.0, 0.0));
    for join in [Join::Miter, Join::Round, Join::Bevel] {
        let mut corners = Vec::new();
        let stroke = Stroke {
            join,
            ..solid(14.0)
        };
        super::stroke(&path, &stroke, everywhere(), 1.0, &mut corners);
        assert!(coverage_at(&corners, at(32.0, 50.2)) > 0.95, "{join:?}");
        for x in [28.0, 32.0, 36.0] {
            let covered = coverage_at(&corners, at(x, 51.8));
            assert!(covered < 0.05, "{join:?}: {covered} at {x}");
        }
    }
}

#[test]
fn a_mitre_between_two_curves_follows_their_ends() {
    let at = |x: f32, y: f32| Point { x, y };
    let mut path = Path::new();
    // It comes to (50, 50) going right and leaves it going down.
    path.move_to(at(30.0, 70.0))
        .quad_to(at(30.0, 50.0), at(50.0, 50.0))
        .quad_to(at(50.0, 70.0), at(30.0, 70.0));
    let mut corners = Vec::new();
    super::stroke(&path, &solid(20.0), everywhere(), 1.0, &mut corners);
    for (x, y, expected) in [
        (59.2, 40.8, 1.0),
        (52.0, 40.8, 1.0),
        (59.2, 48.0, 1.0),
        (59.2, 39.2, 0.0),
        (60.8, 40.8, 0.0),
    ] {
        let covered: f32 = coverage_at(&corners, at(x, y));
        assert!((covered - expected).abs() < 0.05, "{covered} at {x}, {y}");
    }
}

#[test]
fn a_mitre_is_whole_where_the_curve_after_it_turns_the_other_way() {
    let at = |x: f32, y: f32| Point { x, y };
    // To the right, a corner of 90 degrees down or up, and at once round to the
    // right again in less room than half the width.
    for down in [1.0, -1.0] {
        let mut path = Path::new();
        path.move_to(at(0.0, 0.0))
            .line_to(at(40.0, 0.0))
            .quad_to(at(40.0, down * 10.0), at(50.0, down * 10.0));
        let mut corners = Vec::new();
        super::stroke(&path, &solid(40.0), everywhere(), 1.0, &mut corners);
        // Outside the corner is a square of 20.
        for (x, up) in [
            (41.0, 19.0),
            (50.0, 10.0),
            (59.0, 19.0),
            (59.0, 10.0),
            (59.0, 1.0),
        ] {
            let covered = coverage_at(&corners, at(x, -down * up));
            assert!(covered > 0.95, "{covered} at {x}, {up}, {down}");
        }
    }
}

#[test]
fn a_closed_line_there_and_back_ends_where_it_turns() {
    let from = Point { x: 70.0, y: 70.0 };
    for degrees in 0..90 {
        let (sin, cos) = (degrees as f32).to_radians().sin_cos();
        let ahead = Point { x: cos, y: sin };
        let to = along(from, ahead, 60.0);
        let mut path = Path::new();
        path.move_to(from)
            .quad_to(from, to)
            .quad_to(to, from)
            .close();
        let mut corners = Vec::new();
        super::stroke(&path, &solid(8.0), everywhere(), 1.0, &mut corners);
        for past in [5.0, 20.0, 40.0] {
            for point in [along(to, ahead, past), along(from, ahead, -past)] {
                let covered = coverage_at(&corners, point);
                assert!(covered < 0.05, "{covered} at {point:?}, {degrees} degrees");
            }
        }
    }
}

#[test]
fn a_big_curve_keeps_to_the_tolerance_up_to_its_end() {
    let at = |x: f32, y: f32| Point { x, y };
    for size in (500..4000).step_by(100) {
        let size = size as f32;
        let mut path = Path::new();
        path.move_to(at(0.0, 0.0))
            .quad_to(at(size, 0.0), at(size, size));
        let (stops, _) = &polylines(&path, 0.0, 1.0)[0];
        for pair in stops.windows(2) {
            // Furthest from a piece is the curve halfway between its ends.
            let [from, to] = [pair[0].at, pair[1].at];
            let t = ((from.y / size).sqrt() + (to.y / size).sqrt()) / 2.0;
            let halfway = at((2.0 - t) * t * size, t * t * size);
            let off = cross(unit(sub(to, from)), sub(halfway, from)).abs();
            assert!(off < 1.1 * TOLERANCE, "{off} from {from:?} to {to:?}");
        }
    }
}

#[test]
fn a_stroke_wider_than_what_it_goes_round_has_no_hole() {
    let mut round = Path::new();
    round
        .move_to(Point { x: 5.0, y: -3.0 })
        .arc_to((8.0, 8.0), 0.0, false, true, Point { x: 5.0, y: 13.0 })
        .arc_to((8.0, 8.0), 0.0, false, true, Point { x: 5.0, y: -3.0 })
        .close();
    for (name, path, reach) in [("square", square(10.0), 5.0), ("circle", round, 8.0)] {
        for wider in [1.0, 2.0, 3.0, 5.0, 8.0, 12.0] {
            let mut corners = Vec::new();
            let stroke = solid(2.0 * (reach + wider));
            super::stroke(&path, &stroke, everywhere(), 1.0, &mut corners);
            for (x, y) in [(5.0, 5.0), (4.1, 5.3), (6.0, 7.5), (2.0, 3.0), (8.7, 1.2)] {
                let covered = coverage_at(&corners, Point { x, y });
                assert!(covered > 0.95, "{name}, {wider}: {covered} at {x}, {y}");
            }
        }
    }
}

#[test]
fn a_corner_longer_than_its_arm_covers_what_the_other_arm_does_not() {
    let at = |x: f32, y: f32| Point { x, y };
    // A turn of 60 degrees to the right, and an arm of 6 or one that goes on
    // turning in less room than half the width.
    let (mut short, mut round) = (Path::new(), Path::new());
    short
        .move_to(at(0.0, 0.0))
        .line_to(at(40.0, 0.0))
        .line_to(at(43.0, 5.2));
    round
        .move_to(at(0.0, 0.0))
        .line_to(at(40.0, 0.0))
        .quad_to(at(41.0, 1.7), at(40.3, 3.4));
    for path in [short, round] {
        let mut corners = Vec::new();
        super::stroke(&path, &solid(20.0), everywhere(), 1.0, &mut corners);
        // The first arm goes to x = 40 across all of its width.
        for y in [2.0, 5.0, 9.0] {
            let covered = coverage_at(&corners, at(39.0, y));
            assert!(covered > 0.95, "{covered} at {y} of {path:?}");
        }
    }
}

/// Checks how much a stroke along SVG path data covers of some points.
fn assert_covers(
    data: &str,
    stroke: &Stroke,
    pixel: f32,
    points: impl IntoIterator<Item = (f32, f32)>,
    expected: f32,
) {
    let path = Path::from_svg_data(data).expect("path data");
    let mut corners = Vec::new();
    super::stroke(&path, stroke, everywhere(), pixel, &mut corners);
    for (x, y) in points {
        let covered: f32 = coverage_at(&corners, Point { x, y });
        assert!(
            (covered - expected).abs() < 0.05,
            "{covered} at {x}, {y} of {data}"
        );
    }
}

#[test]
fn a_stroke_covers_all_that_its_curve_turns_over_and_no_more() {
    for (data, point, expected) in [
        // Before and after it turns back within a pixel it bends the other way.
        ("M70 146C154 60 162 111 146 85", (159.7, 68.0), 1.0),
        ("M70 146C154 59 159 111 146 85", (160.4, 68.0), 1.0),
        // Within a pixel it turns more than half way round.
        (
            "M70.2 146C155.2 60.7 160.9 106.9 146.4 85",
            (160.5, 71.7),
            1.0,
        ),
        // It stops before its end, and there it has no direction of its own.
        (
            "M107.76 170.4C80.88 116.28 130.44 61.44 130.44 61.44",
            (150.0, 70.0),
            0.0,
        ),
    ] {
        assert_covers(data, &solid(60.0), 1.0, [point], expected);
    }
}

#[test]
fn a_stroke_that_crosses_itself_is_whole_and_covers_nothing_beside_it() {
    let round = |width: f32| Stroke {
        join: Join::Round,
        ..solid(width)
    };
    assert_covers(
        "M1.2 108.7L43.6 39.6L131.3 71.8C75.5 24.4 19.9 106.1 139.3 14",
        &round(60.0),
        1.0,
        [(138.0, 55.7), (145.6, 53.1), (135.4, 74.7)],
        1.0,
    );
    assert_covers(
        "M4.2 149.9Q53.6 2.7 58.6 64.8Q130.1 97.2 4.2 149.9Z",
        &Stroke {
            dash: Some(Dash::new([30.0, 20.0])),
            ..round(30.0)
        },
        1.0,
        [(71.5, 65.1), (60.7, 72.3), (66.0, 66.0)],
        0.0,
    );
    // Its outline has sides a fraction of a pixel long.
    assert_covers(
        "M130.08 64.68C95.04 61.92 167.76 90.48 168.84 97.56",
        &round(60.0),
        0.5,
        [(133.113, 73.741)],
        1.0,
    );
}

#[test]
fn a_stroke_far_from_zero_is_whole_too() {
    let stroke = Stroke {
        cap: Cap::Round,
        join: Join::Round,
        ..solid(60.0)
    };
    assert_covers(
        "M3147.96 3099.48Q3163.44 3089.76 3093.96 3060.12",
        &solid(60.0),
        0.5,
        [(3153.968, 3094.791)],
        1.0,
    );
    assert_covers(
        "M30139.92 30107.04Q30108.12 30133.68 30176.76 30105.6Q30141.36 30077.76 30125.52 30129.12",
        &stroke,
        0.5,
        [(30181.122, 30107.113)],
        1.0,
    );
}

#[test]
fn lines_that_cross_each_other_many_times_do_not_take_long() {
    let mut wires = Path::new();
    for wire in 0..130 {
        let y = (wire * 97 % 130) as f32 * 6.0;
        wires.move_to(Point { x: 0.0, y }).line_to(Point {
            x: 500.0,
            y: 800.0 - y,
        });
    }
    let started = std::time::Instant::now();
    stroked(&wires, &solid(2.0));
    let elapsed = started.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn a_subpath_without_a_move_begins_where_the_last_one_did() {
    let at = |x: f32, y: f32| Point { x, y };
    let mut path = Path::new();
    // A move and a close with nothing to them draw nothing.
    path.close()
        .move_to(at(90.0, 90.0))
        .move_to(at(10.0, 10.0))
        .line_to(at(30.0, 10.0))
        .line_to(at(30.0, 30.0))
        .close()
        .close()
        .line_to(at(10.0, 50.0));
    let mut corners = Vec::new();
    let stroke = Stroke {
        cap: Cap::Round,
        ..solid(4.0)
    };
    super::stroke(&path, &stroke, everywhere(), 1.0, &mut corners);
    for (x, y, expected) in [(10.0, 40.0, 1.0), (90.0, 90.0, 0.0), (0.0, 0.0, 0.0)] {
        let covered: f32 = coverage_at(&corners, at(x, y));
        assert!((covered - expected).abs() < 0.05, "{covered} at {x}, {y}");
    }
}

#[test]
fn a_filled_shape_is_the_same_closed_or_back_where_it_began() {
    let mut open = Path::new();
    open.move_to(Point { x: 0.0, y: 0.0 })
        .line_to(Point { x: 9.0, y: 0.0 })
        .line_to(Point { x: 9.0, y: 9.0 })
        .line_to(Point { x: 0.0, y: 9.0 })
        .line_to(Point { x: 0.0, y: 0.0 });
    let filled = [open, square(9.0)].map(|path| {
        let mut corners = Vec::new();
        fill(&path, FillRule::NonZero, 1.0, &mut corners);
        corners
    });
    assert_eq!(filled[0], filled[1]);
}

/// Whether a stroke with round joins covers `point`, by what a stroke is and
/// not by how it is drawn: it covers what lies on a normal of the path, no
/// further than `half` its width away. Along the path the distance to such a
/// point stops growing or shrinking there, and so it does at a corner or a
/// round end for the points past it.
///
/// The path is given as sides between corners, and those as points with the way
/// the path goes there and how far inside a dash they are, of which `late` is
/// left out at both its ends.
fn swept(
    sides: &[Vec<(Point, Point, f32)>],
    half: f32,
    round_ends: bool,
    late: f32,
    point: Point,
) -> bool {
    let mut last = None;
    for side in sides {
        for (number, &(at, ahead, inside)) in side.iter().enumerate() {
            let to = sub(point, at);
            let near = inside >= late && to.x * to.x + to.y * to.y <= half * half;
            let closer = to.x * ahead.x + to.y * ahead.y > 0.0;
            let here = match last {
                // No normal goes to the inside of a corner.
                Some((was_near, came)) => was_near && came != closer && (came || number > 0),
                None => round_ends && !closer,
            };
            if near && here {
                return true;
            }
            last = Some((near, closer));
        }
    }
    round_ends && last == Some((true, true))
}

/// Numbers that look random and are the same each time.
struct Numbers(u32);

impl Numbers {
    fn below(&mut self, end: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) % end
    }

    fn point(&mut self) -> Point {
        Point {
            x: self.below(1500) as f32 / 10.0,
            y: self.below(1500) as f32 / 10.0,
        }
    }
}

#[test]
fn a_stroke_covers_what_the_normals_of_its_path_pass_over() {
    const STEPS: u16 = 200;
    let mut numbers = Numbers(1);
    for number in 0..300 {
        let count = 1 + numbers.below(3);
        let closed = count > 1 && numbers.below(3) == 0;
        let dashed = numbers.below(3) == 0;
        let round_ends = !(closed || dashed) && numbers.below(2) == 0;
        let half = [2.0, 6.0, 15.0, 30.0][numbers.below(4) as usize];
        let start = numbers.point();
        let mut path = Path::new();
        path.move_to(start);
        let (mut from, mut long) = (start, 0.0);
        let mut sides: Vec<Vec<_>> = Vec::new();
        for side in 1..=count {
            let end = numbers.point();
            let to = if closed && side == count { start } else { end };
            // One control point of eight is an end of the curve as well.
            let mut control = |end: Point| match numbers.below(8) {
                0 => end,
                _ => numbers.point(),
            };
            let (first, second) = (control(from), control(to));
            let [a, b, c, d] = [from, first, second, to].map(|at| math::point(at.x, at.y));
            let (ctrl1, ctrl2) = match numbers.below(3) {
                0 => {
                    path.line_to(to);
                    (a, d)
                }
                1 => {
                    path.quad_to(first, to);
                    (a.lerp(b, 2.0 / 3.0), d.lerp(b, 2.0 / 3.0))
                }
                _ => {
                    path.cubic_to(first, second, to);
                    (b, c)
                }
            };
            let curve = CubicBezierSegment {
                from: a,
                ctrl1,
                ctrl2,
                to: d,
            };
            let mut before = a;
            let passed = (0..=STEPS).map(|step| {
                // An end that is a control point as well has no direction.
                let t = (f32::from(step) / f32::from(STEPS)).clamp(1.0e-3, 1.0 - 1.0e-3);
                let (at, ahead) = (curve.sample(t), curve.derivative(t));
                long += (at - before).length();
                before = at;
                let [at, ahead] = [at.to_vector(), ahead].map(|v| Point { x: v.x, y: v.y });
                // Dashes of 30 with 20 between them.
                let into: f32 = long % 50.0;
                let inside = (15.0 - (into - 15.0).abs()).max(into - 50.0);
                (at, ahead, if dashed { inside } else { f32::MAX })
            });
            sides.push(passed.collect());
            from = to;
        }
        if closed {
            path.close();
            // The corner where it ends is one like the others.
            sides.push(sides[0].clone());
        }
        let stroke = Stroke {
            join: Join::Round,
            cap: if round_ends { Cap::Round } else { Cap::Butt },
            dash: dashed.then(|| Dash::new([30.0, 20.0])),
            ..solid(2.0 * half)
        };
        let mut corners = Vec::new();
        super::stroke(&path, &stroke, everywhere(), 1.0, &mut corners);
        for _ in 0..100 {
            let point = numbers.point();
            let covers = swept(&sides, half, round_ends, 0.0, point);
            let expected = f32::from(u8::from(covers));
            let wrong = |at: Point| (coverage_at(&corners, at) - expected).abs() > 0.1;
            if !wrong(point) {
                continue;
            }
            // It may be at an edge or the end of a dash.
            let around = |away: f32| {
                (0..8).map(move |turn| {
                    let direction = turned(Point { x: 1.0, y: 0.0 }, turn as f32 * 0.785);
                    along(point, direction, away)
                })
            };
            let edge = around(0.6).chain(around(1.3)).any(|at| {
                let covered =
                    [-1.3, 0.0, 1.3].map(|late| swept(&sides, half, round_ends, late, at));
                covered != [covers; 3]
            });
            assert!(
                edge,
                "{point:?} of stroke {number}, covered {covers}: {stroke:?} {path:?}"
            );
        }
    }
}
