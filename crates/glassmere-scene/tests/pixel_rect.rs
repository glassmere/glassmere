//! The pixels a logical rectangle touches, which the CPU renderer clips by and
//! the GPU renderer scissors by, in one function.
use glassmere_scene::{Rect, pixel_rect};

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn a_rectangle_is_rounded_outward_and_kept_inside_the_surface() {
    // (rectangle, origin, scale, size) and the pixels it touches.
    let cases = [
        // On the pixel grid.
        (
            rect(2.0, 3.0, 10.0, 5.0),
            [0.0; 2],
            1.0,
            [100, 100],
            [2, 3, 10, 5],
        ),
        // The near edge rounds down and the far edge up.
        (
            rect(0.5, 0.5, 1.0, 1.0),
            [0.0; 2],
            1.0,
            [100, 100],
            [0, 0, 2, 2],
        ),
        (
            rect(1.25, 1.25, 1.0, 1.0),
            [0.0; 2],
            2.0,
            [100, 100],
            [2, 2, 3, 3],
        ),
        // Relative to the surface's corner.
        (
            rect(10.0, 10.0, 5.0, 5.0),
            [8.0, 7.0],
            1.0,
            [100, 100],
            [2, 3, 5, 5],
        ),
        // Cut at the surface's edges.
        (
            rect(-5.0, -5.0, 200.0, 200.0),
            [0.0; 2],
            1.0,
            [50, 40],
            [0, 0, 50, 40],
        ),
        // Wholly outside: no area, whichever side.
        (
            rect(-20.0, 0.0, 10.0, 10.0),
            [0.0; 2],
            1.0,
            [50, 40],
            [0, 0, 0, 10],
        ),
        (
            rect(60.0, 0.0, 10.0, 10.0),
            [0.0; 2],
            1.0,
            [50, 40],
            [50, 0, 0, 10],
        ),
        // Nothing to touch.
        (rect(5.0, 5.0, 0.0, 10.0), [0.0; 2], 1.0, [50, 40], [0; 4]),
        (rect(5.0, 5.0, 10.0, -1.0), [0.0; 2], 1.0, [50, 40], [0; 4]),
    ];
    for (rect, origin, scale, size, expected) in cases {
        assert_eq!(
            pixel_rect(rect, origin, scale, size),
            expected,
            "{rect:?} at {origin:?}, scale {scale}, in {size:?}"
        );
    }
}
