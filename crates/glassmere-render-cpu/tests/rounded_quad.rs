//! `Primitive::RoundedQuad`: a radius at each corner, and four equal ones draw
//! exactly what a `Quad` of that radius draws.
use glassmere_render_cpu::CpuRenderer;
use glassmere_scene::{Color, Corners, Primitive, Rect, Scene, Size};

const SIDE: u32 = 64;
const INK: Color = Color(20, 40, 160, 255);
const WHITE: Color = Color::WHITE;

fn render(scale: f32, primitive: Primitive) -> (Vec<u8>, usize) {
    let scene = Scene {
        size: Size::new(SIDE as f32, SIDE as f32),
        primitives: vec![primitive],
    };
    let side = (SIDE as f32 * scale).ceil() as u32;
    let pixels = CpuRenderer::new()
        .render([side; 2], scale, &scene, WHITE)
        .to_vec();
    (pixels, side as usize)
}

fn at(pixels: &[u8], side: usize, x: usize, y: usize) -> [u8; 4] {
    pixels[(y * side + x) * 4..][..4].try_into().unwrap()
}

const BOX: Rect = Rect {
    x: 8.0,
    y: 8.0,
    width: 40.0,
    height: 30.0,
};

fn rounded(corners: Corners) -> Primitive {
    Primitive::RoundedQuad {
        rect: BOX,
        color: INK,
        corners,
    }
}

#[test]
fn four_equal_corners_draw_what_a_quad_of_that_radius_draws() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        for radius in [0.0, 6.0, 15.0, 100.0] {
            let quad = Primitive::Quad {
                rect: BOX,
                color: INK,
                radius,
            };
            assert!(
                render(scale, quad).0 == render(scale, rounded(Corners::all(radius))).0,
                "radius {radius} at scale {scale}"
            );
        }
    }
}

#[test]
fn a_header_is_round_on_top_and_square_below() {
    for scale in [1.0, 1.5] {
        let (pixels, side) = render(scale, rounded(Corners::top(10.0)));
        let px = |x: f32, y: f32| at(&pixels, side, (x * scale) as usize, (y * scale) as usize);
        // The rounded corners show the window behind them, the square ones the fill.
        assert_eq!(px(8.0, 8.0), [255; 4], "top left, scale {scale}");
        assert_eq!(px(47.0, 8.0), [255; 4], "top right, scale {scale}");
        assert_eq!(
            px(8.0, 37.0),
            [20, 40, 160, 255],
            "bottom left, scale {scale}"
        );
        assert_eq!(
            px(47.0, 37.0),
            [20, 40, 160, 255],
            "bottom right, scale {scale}"
        );
        assert_eq!(px(28.0, 23.0), [20, 40, 160, 255], "middle, scale {scale}");
        // Along the arc a pixel is a mix of fill and window.
        let blended = (8..16)
            .flat_map(|y| (8..16).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let value = px(x as f32, y as f32)[0];
                value > 20 && value < 255
            })
            .count();
        assert!(blended > 0, "the corner is anti-aliased at scale {scale}");
    }
}

#[test]
fn a_radius_larger_than_the_box_is_limited_not_drawn_past_it() {
    let (pixels, side) = render(1.0, rounded(Corners::new(500.0, 0.0, 0.0, 0.0)));
    assert_eq!(at(&pixels, side, 4, 4), [255; 4], "outside the box");
    assert_eq!(at(&pixels, side, 8, 8), [255; 4], "the one round corner");
    assert_eq!(
        at(&pixels, side, 47, 8),
        [20, 40, 160, 255],
        "a square corner"
    );
    assert_eq!(
        at(&pixels, side, 47, 37),
        [20, 40, 160, 255],
        "a square corner"
    );
    assert_eq!(
        at(&pixels, side, 8, 37),
        [20, 40, 160, 255],
        "a square corner"
    );
}

#[test]
fn square_edges_of_a_box_with_round_corners_tile_like_a_quad() {
    // A body that is round below, under a header whose bottom edge falls
    // between device pixels: the two leave no seam.
    let scale = 1.25;
    let header = Primitive::Quad {
        rect: Rect {
            x: 8.0,
            y: 8.0,
            width: 40.0,
            height: 30.0,
        },
        color: INK,
        radius: 0.0,
    };
    let body = Primitive::RoundedQuad {
        rect: Rect {
            x: 8.0,
            y: 38.0,
            width: 40.0,
            height: 20.0,
        },
        color: INK,
        corners: Corners::bottom(8.0),
    };
    let scene = Scene {
        size: Size::new(SIDE as f32, SIDE as f32),
        primitives: vec![header, body],
    };
    let side = (SIDE as f32 * scale) as usize;
    let pixels = CpuRenderer::new()
        .render([side as u32; 2], scale, &scene, WHITE)
        .to_vec();
    for y in 44..52 {
        assert_eq!(at(&pixels, side, 30, y), [20, 40, 160, 255], "row {y}");
    }
}
