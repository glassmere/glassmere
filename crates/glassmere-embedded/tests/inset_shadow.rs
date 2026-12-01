//! Pins that an inset `Primitive::Shadow` is drawn by `EmbeddedRenderer` as
//! `CpuRenderer` draws it: the shape that is blurred is the rectangle grown by
//! `spread` and moved by `offset`, and the shadow is what it does not cover,
//! inside the unmoved rectangle.
use glassmere_embedded::{EmbeddedRenderer, Framebuffer, Rgb888};
use glassmere_render_cpu::CpuRenderer;
use glassmere_scene::{Color, Point, Primitive, Rect, Scene, Size};

const SIDE: u32 = 64;
const BACKGROUND: Color = Color(255, 255, 255, 255);

fn shadow(blur: f32, spread: f32, offset: (f32, f32)) -> Scene {
    Scene {
        size: Size::new(SIDE as f32, SIDE as f32),
        primitives: vec![Primitive::Shadow {
            rect: Rect {
                x: 8.0,
                y: 8.0,
                width: 48.0,
                height: 48.0,
            },
            radius: 4.0,
            color: Color(0, 0, 0, 255),
            blur,
            spread,
            offset: Point {
                x: offset.0,
                y: offset.1,
            },
            inset: true,
        }],
    }
}

fn embedded(scene: &Scene) -> Vec<u8> {
    let mut pixels = vec![Rgb888::default(); (SIDE * SIDE) as usize];
    let mut frame = Framebuffer::new(&mut pixels, SIDE, SIDE);
    EmbeddedRenderer::default().render(scene, &mut frame, Some(BACKGROUND));
    pixels.iter().map(|pixel| pixel.0[0]).collect()
}

fn cpu(scene: &Scene) -> Vec<u8> {
    let mut renderer = CpuRenderer::new();
    let rgba = renderer.render([SIDE; 2], 1.0, scene, BACKGROUND);
    rgba.chunks(4).map(|pixel| pixel[0]).collect()
}

/// Both renderers darken the same pixels: none is nearly black in one and
/// nearly white in the other, and the dark and light pixels are the same ones
/// to within a few pixels of the blurred edge. The two do not mix colours the
/// same way, so the pixels in between are not compared.
#[test]
fn spread_and_offset_shape_the_inset_shadow_as_in_the_cpu_renderer() {
    for (blur, spread, offset) in [
        (2.0, -6.0, (0.0, 0.0)),
        (2.0, 0.0, (8.0, 0.0)),
        (2.0, -3.0, (-6.0, 5.0)),
        (2.0, 4.0, (10.0, 0.0)),
    ] {
        let scene = shadow(blur, spread, offset);
        let (ours, theirs) = (embedded(&scene), cpu(&scene));
        let opposite = ours
            .iter()
            .zip(&theirs)
            .filter(|(a, b)| (**a < 30 && **b > 225) || (**a > 225 && **b < 30))
            .count();
        assert_eq!(opposite, 0, "{blur} {spread} {offset:?}");
        let dark = |pixels: &[u8]| pixels.iter().filter(|pixel| **pixel < 100).count();
        let (a, b) = (dark(&ours), dark(&theirs));
        assert!(a.abs_diff(b) * 4 <= a.max(b), "{a} and {b} dark pixels");
    }
    // A spread of -6 leaves a frame: the first case is dark somewhere.
    let scene = shadow(2.0, -6.0, (0.0, 0.0));
    assert!(embedded(&scene).iter().any(|pixel| *pixel < 30));
}

/// A spread that eats the rectangle leaves nothing to blur, and an inset shadow
/// then darkens all of the rectangle.
#[test]
fn a_spread_that_eats_the_rectangle_darkens_all_of_it() {
    let pixels = embedded(&shadow(2.0, -30.0, (0.0, 0.0)));
    let at = |x: u32, y: u32| pixels[(y * SIDE + x) as usize];
    assert_eq!(at(32, 32), 0);
    assert_eq!(at(10, 10), 0);
    assert_eq!(at(54, 32), 0);
    assert_eq!(at(4, 32), 255);
}
