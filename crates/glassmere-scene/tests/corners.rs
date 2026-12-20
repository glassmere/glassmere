//! `Corners`: the constructors, the limit CSS puts on radii, and the path of a
//! rectangle with a radius at each corner.
use glassmere_scene::{Corners, Path, Point, Primitive, Rect, Segment};

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn the_constructors_name_the_corners_clockwise_from_the_top_left() {
    assert_eq!(Corners::ZERO, Corners::default());
    assert_eq!(Corners::all(4.0), Corners::new(4.0, 4.0, 4.0, 4.0));
    let corners = Corners::new(1.0, 2.0, 3.0, 4.0);
    assert_eq!(
        (
            corners.top_left,
            corners.top_right,
            corners.bottom_right,
            corners.bottom_left
        ),
        (1.0, 2.0, 3.0, 4.0)
    );
    assert_eq!(Corners::top(8.0), Corners::new(8.0, 8.0, 0.0, 0.0));
    assert_eq!(Corners::bottom(8.0), Corners::new(0.0, 0.0, 8.0, 8.0));
    assert_eq!(corners.smallest(), 1.0);
    assert_eq!(Corners::top(8.0).smallest(), 0.0);
    assert_eq!(Corners::new(f32::NAN, 5.0, 6.0, 7.0).smallest(), 5.0);
}

#[test]
fn radii_that_fit_are_kept() {
    let corners = Corners::new(4.0, 8.0, 2.0, 0.0);
    assert_eq!(corners.limited(100.0, 100.0), corners);
    // The two on one side may use all of it, if each is at most half the shorter side.
    assert_eq!(Corners::top(20.0).limited(100.0, 40.0), Corners::top(20.0));
}

/// Whether each radius is within a hair of the one expected.
fn near(corners: Corners, expected: Corners) -> bool {
    let radii = |c: Corners| [c.top_left, c.top_right, c.bottom_right, c.bottom_left];
    radii(corners)
        .iter()
        .zip(radii(expected))
        .all(|(got, want)| (got - want).abs() < 1e-4)
}

#[test]
fn radii_that_do_not_fit_are_scaled_together_as_css_does() {
    // 50 + 50 along the top of a box 60 wide: all four shrink by 60/100.
    let limited = Corners::new(50.0, 50.0, 10.0, 0.0).limited(60.0, 200.0);
    assert!(
        near(limited, Corners::new(30.0, 30.0, 6.0, 0.0)),
        "{limited:?}"
    );
    // The tightest side decides, not the nearest one.
    let limited = Corners::new(40.0, 40.0, 0.0, 40.0).limited(200.0, 50.0);
    assert!(
        near(limited, Corners::new(25.0, 25.0, 0.0, 25.0)),
        "{limited:?}"
    );
}

#[test]
fn one_radius_does_not_take_more_than_half_the_shorter_side() {
    // CSS would let the one corner take the whole top, 60 wide.
    let limited = Corners::new(60.0, 0.0, 0.0, 0.0).limited(60.0, 200.0);
    assert_eq!(limited, Corners::new(30.0, 0.0, 0.0, 0.0));
}

#[test]
fn four_equal_radii_stop_at_half_the_shorter_side() {
    for radius in [100.0, 6.0, f32::INFINITY] {
        let limited = Corners::all(radius).limited(40.0, 12.0);
        assert_eq!(limited, Corners::all(6.0), "{radius}");
    }
    assert_eq!(Corners::all(3.0).limited(40.0, 12.0), Corners::all(3.0));
}

#[test]
fn a_radius_that_is_not_a_number_or_is_negative_is_square() {
    let limited = Corners::new(f32::NAN, -3.0, f32::NEG_INFINITY, 5.0).limited(100.0, 100.0);
    assert_eq!(limited, Corners::new(0.0, 0.0, 0.0, 5.0));
    assert_eq!(
        Corners::new(f32::INFINITY, 0.0, 0.0, 0.0).limited(100.0, 40.0),
        Corners::new(20.0, 0.0, 0.0, 0.0)
    );
    // A box with no room has no radius.
    assert_eq!(Corners::all(5.0).limited(0.0, 10.0), Corners::ZERO);
    assert_eq!(Corners::top(5.0).limited(-4.0, 10.0), Corners::ZERO);
    assert_eq!(Corners::top(5.0).limited(f32::NAN, 10.0), Corners::ZERO);
}

#[test]
fn a_moved_rounded_quad_keeps_its_corners() {
    let quad = Primitive::RoundedQuad {
        rect: rect(1.0, 2.0, 30.0, 10.0),
        color: glassmere_scene::Color::WHITE,
        corners: Corners::top(4.0),
    };
    let Primitive::RoundedQuad {
        rect: moved,
        corners,
        ..
    } = quad.translated(Point { x: 10.0, y: 20.0 })
    else {
        panic!("a moved rounded quad is a rounded quad");
    };
    assert_eq!(moved, rect(11.0, 22.0, 30.0, 10.0));
    assert_eq!(corners, Corners::top(4.0));
}

/// The end points of the segments, `None` for a close.
fn ends(path: &Path) -> Vec<Option<(f32, f32)>> {
    path.segments()
        .iter()
        .map(|segment| match *segment {
            Segment::Move(to)
            | Segment::Line(to)
            | Segment::Quad(_, to)
            | Segment::Cubic(_, _, to) => Some((to.x, to.y)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_path_with_four_equal_corners_is_the_rounded_rect() {
    let rect = rect(10.0, 20.0, 40.0, 30.0);
    for radius in [0.0, 3.0, 100.0] {
        assert_eq!(
            Path::rounded_rect_corners(rect, Corners::all(radius)),
            Path::rounded_rect(rect, radius),
            "{radius}"
        );
    }
}

#[test]
fn a_square_corner_has_no_curve_and_a_round_one_has_a_curve() {
    let rect = rect(10.0, 20.0, 40.0, 30.0);
    let path = Path::rounded_rect_corners(rect, Corners::top(5.0));
    assert_eq!(path.bounds(), rect);
    // Top edge, top right curve, right edge, along the bottom, up the left edge,
    // top left curve, close.
    assert_eq!(
        ends(&path),
        [
            Some((15.0, 20.0)),
            Some((45.0, 20.0)),
            Some((50.0, 25.0)),
            Some((50.0, 50.0)),
            Some((10.0, 50.0)),
            Some((10.0, 25.0)),
            Some((15.0, 20.0)),
            None,
        ]
    );
    let curves = path
        .segments()
        .iter()
        .filter(|segment| matches!(segment, Segment::Cubic(..)))
        .count();
    assert_eq!(curves, 2);
    let square = Path::rounded_rect_corners(rect, Corners::ZERO);
    assert_eq!(square, Path::rounded_rect(rect, 0.0));
}
