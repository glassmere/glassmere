//! Pins what the documentation of `Primitive::Image`, `Primitive::PushLayer`
//! and `Stroke::miter_limit` says about the CPU renderer: a tint multiplies the
//! image's alpha by its own, an opacity above one counts as one and one of zero
//! or less draws nothing, and the miter limit is the length of the corner from
//! its inside to its tip in stroke widths.
use glassmere_render_cpu::CpuRenderer;
use glassmere_scene::{
    Affine, Color, Image, Join, Path, Point, Primitive, Rect, Scene, Size, Stroke,
};

const SIDE: usize = 64;
const BLACK: Color = Color(0, 0, 0, 255);

fn render(primitives: Vec<Primitive>) -> Vec<u8> {
    let scene = Scene {
        size: Size::new(SIDE as f32, SIDE as f32),
        primitives,
    };
    CpuRenderer::new()
        .render([SIDE as u32; 2], 1.0, &scene, Color::WHITE)
        .to_vec()
}

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    pixels[(y * SIDE + x) * 4..][..4].try_into().unwrap()
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn a_tint_replaces_the_colour_and_its_alpha_scales_the_images() {
    let opaque = Image::from_premultiplied(1, 1, vec![255, 255, 255, 255]).unwrap();
    let half = Image::from_premultiplied(1, 1, vec![128, 128, 128, 128]).unwrap();
    let draw = |image: &Image, tint| {
        let pixels = render(vec![Primitive::Image {
            rect: rect(0.0, 0.0, 32.0, 32.0),
            image: image.clone(),
            source: rect(0.0, 0.0, 1.0, 1.0),
            tint,
            radius: 0.0,
        }]);
        pixel(&pixels, 16, 16)
    };
    // Red at half alpha over white, and half-transparent red at full alpha.
    let half_red = [255, 187, 187, 255];
    assert_eq!(draw(&opaque, Some(Color(255, 0, 0, 128))), half_red);
    assert_eq!(draw(&half, Some(Color(255, 0, 0, 255))), half_red);
    assert_eq!(draw(&opaque, None), [255; 4]);
}

#[test]
fn a_layer_above_full_opacity_is_opaque_and_one_at_zero_or_less_draws_nothing() {
    let shown = |opacity: f32| {
        let pixels = render(vec![
            Primitive::PushLayer {
                bounds: rect(0.0, 0.0, 64.0, 64.0),
                opacity,
                transform: Affine::IDENTITY,
            },
            Primitive::Quad {
                rect: rect(0.0, 0.0, 64.0, 64.0),
                color: BLACK,
                radius: 0.0,
            },
            Primitive::PopLayer,
        ]);
        pixel(&pixels, 32, 32)
    };
    assert_eq!(shown(2.0), [0, 0, 0, 255]);
    assert_eq!(shown(1.0), [0, 0, 0, 255]);
    assert_eq!(shown(0.5), [187, 187, 187, 255]);
    for gone in [0.0, -1.0, f32::NAN] {
        assert_eq!(shown(gone), [255; 4], "{gone}");
    }
}

#[test]
fn a_right_angle_is_mitred_from_a_limit_of_its_length_in_widths() {
    // The corner of a right angle is the square root of two widths long, from
    // the inside corner to the tip.
    let tip = |miter_limit: f32| {
        let mut path = Path::new();
        path.move_to(Point { x: 10.0, y: 32.0 })
            .line_to(Point { x: 32.0, y: 32.0 })
            .line_to(Point { x: 32.0, y: 54.0 });
        let pixels = render(vec![Primitive::Path {
            path,
            fill: None,
            stroke: Some(Stroke {
                width: 10.0,
                color: BLACK,
                join: Join::Miter,
                miter_limit,
                ..Stroke::default()
            }),
        }]);
        // The tip is at (37, 27); this pixel is just inside it.
        pixel(&pixels, 36, 28)
    };
    assert_eq!(tip(1.3), [255; 4]);
    assert_eq!(tip(1.4), [255; 4]);
    assert_eq!(tip(1.42), [0, 0, 0, 255]);
    assert_eq!(tip(4.0), [0, 0, 0, 255]);
    for bevelled in [1.0, 0.0, f32::NAN, f32::INFINITY] {
        assert_eq!(tip(bevelled), [255; 4], "{bevelled}");
    }
}
