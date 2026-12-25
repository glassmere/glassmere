//! Pins what an inset `Primitive::Shadow` draws in the CPU renderer, which is
//! what the wgpu renderer draws: the rectangle grown by `spread` and moved by
//! `offset` is what is blurred, and the shadow is what that shape does not
//! cover, inside the unmoved rectangle.
use glassmere_render_cpu::CpuRenderer;
use glassmere_scene::{Color, Point, Primitive, Rect, Scene, Size};

const SIDE: usize = 64;
const WHITE: [u8; 4] = [255; 4];
const BLACK: [u8; 4] = [0, 0, 0, 255];

/// A shadow of an opaque black rectangle from (8, 8) to (56, 56).
fn shadow(blur: f32, spread: f32, offset: (f32, f32), inset: bool) -> Primitive {
    Primitive::Shadow {
        rect: Rect {
            x: 8.0,
            y: 8.0,
            width: 48.0,
            height: 48.0,
        },
        radius: 0.0,
        color: Color(0, 0, 0, 255),
        blur,
        spread,
        offset: Point {
            x: offset.0,
            y: offset.1,
        },
        inset,
    }
}

fn render(primitive: Primitive) -> Vec<u8> {
    let scene = Scene {
        size: Size::new(SIDE as f32, SIDE as f32),
        primitives: vec![primitive],
    };
    CpuRenderer::default()
        .render([SIDE as u32; 2], 1.0, &scene, Color::WHITE)
        .to_vec()
}

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    pixels[(y * SIDE + x) * 4..][..4].try_into().unwrap()
}

/// A negative spread shrinks the shape that is blurred, so the shadow is a
/// frame inside the rectangle as wide as the spread.
#[test]
fn spread_shrinks_the_shape_and_widens_the_inset_frame() {
    let pixels = render(shadow(0.0, -6.0, (0.0, 0.0), true));
    assert_eq!(pixel(&pixels, 10, 32), BLACK);
    assert_eq!(pixel(&pixels, 32, 10), BLACK);
    assert_eq!(pixel(&pixels, 53, 32), BLACK);
    assert_eq!(pixel(&pixels, 32, 32), WHITE);
    assert_eq!(pixel(&pixels, 16, 32), WHITE);
    // Nothing outside the rectangle.
    assert_eq!(pixel(&pixels, 4, 32), WHITE);
    assert_eq!(pixel(&pixels, 60, 32), WHITE);
}

/// A positive spread grows the shape past the rectangle: nothing is left to
/// darken.
#[test]
fn a_positive_spread_leaves_the_inset_shadow_nothing_to_darken() {
    let pixels = render(shadow(0.0, 4.0, (0.0, 0.0), true));
    assert!(pixels.chunks(4).all(|pixel| pixel == WHITE));
}

/// The offset moves the shape that is blurred, not the rectangle that the
/// shadow is kept inside.
#[test]
fn offset_moves_the_shape_and_not_the_rectangle_it_is_kept_in() {
    // The shape covers x 18..66: the left of the rectangle is shadow.
    let pixels = render(shadow(0.0, 0.0, (10.0, 0.0), true));
    assert_eq!(pixel(&pixels, 12, 32), BLACK);
    assert_eq!(pixel(&pixels, 12, 10), BLACK);
    assert_eq!(pixel(&pixels, 30, 32), WHITE);
    assert_eq!(pixel(&pixels, 4, 32), WHITE);
    assert_eq!(pixel(&pixels, 60, 32), WHITE);
    // A positive spread narrows that frame: the shape now covers x 14..70.
    let pixels = render(shadow(0.0, 4.0, (10.0, 0.0), true));
    assert_eq!(pixel(&pixels, 10, 32), BLACK);
    assert_eq!(pixel(&pixels, 16, 32), WHITE);
    // Up and to the left: the frame is on the right and the bottom.
    let pixels = render(shadow(0.0, 0.0, (-10.0, -10.0), true));
    assert_eq!(pixel(&pixels, 52, 32), BLACK);
    assert_eq!(pixel(&pixels, 32, 52), BLACK);
    assert_eq!(pixel(&pixels, 30, 30), WHITE);
    assert_eq!(pixel(&pixels, 60, 60), WHITE);
}

/// With a blur the frame fades inward, and still stops at the rectangle.
#[test]
fn a_blurred_inset_frame_fades_inward_and_stays_in_the_rectangle() {
    let pixels = render(shadow(3.0, -6.0, (0.0, 0.0), true));
    let red = |x: usize| pixel(&pixels, x, 32)[0];
    assert!(
        red(9) < red(13) && red(13) < red(18),
        "{} {} {}",
        red(9),
        red(13),
        red(18)
    );
    assert!(red(9) < 100 && red(24) == 255, "{} {}", red(9), red(24));
    assert_eq!(pixel(&pixels, 4, 32), WHITE);
    assert_eq!(pixel(&pixels, 60, 32), WHITE);
}

/// A spread that eats the rectangle leaves nothing to blur: an inset shadow
/// darkens all of the rectangle, an outer one is not drawn.
#[test]
fn a_spread_that_eats_the_rectangle_darkens_all_of_an_inset_one() {
    let pixels = render(shadow(2.0, -30.0, (0.0, 0.0), true));
    assert_eq!(pixel(&pixels, 32, 32), BLACK);
    assert_eq!(pixel(&pixels, 9, 9), BLACK);
    assert_eq!(pixel(&pixels, 4, 32), WHITE);
    let pixels = render(shadow(2.0, -30.0, (0.0, 0.0), false));
    assert!(pixels.chunks(4).all(|pixel| pixel == WHITE));
}

/// An outer shadow is the grown and moved shape itself.
#[test]
fn an_outer_shadow_is_the_grown_and_moved_shape() {
    let pixels = render(shadow(0.0, 4.0, (6.0, 0.0), false));
    // x from 10 to 66, y from 4 to 60.
    assert_eq!(pixel(&pixels, 12, 32), BLACK);
    assert_eq!(pixel(&pixels, 62, 32), BLACK);
    assert_eq!(pixel(&pixels, 32, 6), BLACK);
    assert_eq!(pixel(&pixels, 8, 32), WHITE);
    assert_eq!(pixel(&pixels, 32, 62), WHITE);
}

/// A square shadow without blur has the hard edges of a square quad, at any
/// scale: it fills the pixels whose centres it holds.
#[test]
fn a_square_shadow_without_blur_has_hard_edges_at_every_scale() {
    for scale in [1.25, 2.0] {
        for inset in [false, true] {
            let scene = Scene {
                size: Size::new(64.0 / scale, 64.0 / scale),
                primitives: vec![shadow_of(
                    Rect {
                        x: 4.0,
                        y: 4.0,
                        width: 10.3,
                        height: 10.3,
                    },
                    if inset { -20.0 } else { 0.0 },
                    inset,
                )],
            };
            let pixels = CpuRenderer::default()
                .render([SIDE as u32; 2], scale, &scene, Color::WHITE)
                .to_vec();
            let soft = pixels
                .chunks(4)
                .filter(|pixel| *pixel != BLACK && *pixel != WHITE)
                .count();
            assert_eq!(soft, 0, "scale {scale}, inset {inset}");
            let first = (4.0 * scale) as usize;
            assert_eq!(pixel(&pixels, first, first + 2), BLACK, "scale {scale}");
        }
    }
}

fn shadow_of(rect: Rect, spread: f32, inset: bool) -> Primitive {
    Primitive::Shadow {
        rect,
        radius: 0.0,
        color: Color(0, 0, 0, 255),
        blur: 0.0,
        spread,
        offset: Point { x: 0.0, y: 0.0 },
        inset,
    }
}
