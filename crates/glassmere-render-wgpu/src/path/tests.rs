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
        polylines(&square(10.0), 1.0),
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
    let dot = vec![(vec![Point { x: 1.0, y: 1.0 }; 2], false)];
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
        vec![
            Point { x: 0.0, y: 0.0 },
            Point { x: 3.0e38, y: 0.0 },
            Point { x: -3.0e38, y: 0.0 },
        ],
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
    for &[(a, ca), (b, cb), (c, cc)] in corners.as_chunks::<3>().0 {
        let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
        if area == 0.0 {
            continue;
        }
        let wa = ((b.x - point.x) * (c.y - point.y) - (c.x - point.x) * (b.y - point.y)) / area;
        let wb = ((c.x - point.x) * (a.y - point.y) - (a.x - point.x) * (c.y - point.y)) / area;
        let wc = 1.0 - wa - wb;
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
