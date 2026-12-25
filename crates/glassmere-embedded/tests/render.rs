//! The primitives, painted by this renderer and by glassmere-render-cpu.
//!
//! The two agree where a pixel is opaque and fully covered. They differ
//! where blending shows: this renderer mixes sRGB values and the CPU renderer
//! mixes light, so edges and translucent colours drift apart by design.
//! Every comparison states how far and for how many pixels.
//!
//! `EMBEDDED_DUMP=<dir>` writes each frame as `<dir>/render_<name>.ppm`.
mod support;

use glassmere_embedded::{
    EmbeddedMeasurer, EmbeddedRenderer, Framebuffer, ImageFilter, RenderOptions, Rgb888,
};
use glassmere_render_cpu::CpuRenderer;
use glassmere_scene::{
    Affine, Color, Fill, FillRule, GradientStop, Image, Path, Point, Primitive, Rect, Scene, Size,
    Stroke,
};

const WIDTH: u32 = 128;
const HEIGHT: u32 = 96;
const BACKGROUND: Color = Color(30, 40, 70, 255);

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn point(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn scene(primitives: Vec<Primitive>) -> Scene {
    Scene {
        size: Size::new(WIDTH as f32, HEIGHT as f32),
        primitives,
    }
}

fn quad(rect: Rect, color: Color, radius: f32) -> Primitive {
    Primitive::Quad {
        rect,
        color,
        radius,
    }
}

fn embedded(scene: &Scene, options: RenderOptions) -> Vec<[u8; 3]> {
    let mut pixels = vec![Rgb888::default(); (WIDTH * HEIGHT) as usize];
    let mut frame = Framebuffer::new(&mut pixels, WIDTH, HEIGHT);
    EmbeddedRenderer::new(glassmere_embedded::FontSet::default(), options).render(
        scene,
        &mut frame,
        Some(BACKGROUND),
    );
    pixels.iter().map(|pixel| pixel.0).collect()
}

fn cpu(scene: &Scene) -> Vec<[u8; 3]> {
    let mut renderer = CpuRenderer::new();
    let rgba = renderer.render([WIDTH, HEIGHT], 1.0, scene, BACKGROUND);
    rgba.chunks(4)
        .map(|pixel| [pixel[0], pixel[1], pixel[2]])
        .collect()
}

/// Paints `primitives` both ways and checks that no pixel is further apart
/// than `tolerance` in any channel.
fn agree(name: &str, primitives: Vec<Primitive>, options: RenderOptions, tolerance: u8) {
    let scene = scene(primitives);
    let (ours, theirs) = (embedded(&scene, options), cpu(&scene));
    support::dump(&format!("render_{name}"), WIDTH, HEIGHT, |x, y| {
        ours[(y * WIDTH + x) as usize]
    });
    let apart: Vec<_> = ours
        .iter()
        .zip(&theirs)
        .enumerate()
        .filter(|(_, (a, b))| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > tolerance))
        .map(|(at, (a, b))| (at as u32 % WIDTH, at as u32 / WIDTH, *a, *b))
        .collect();
    assert!(
        apart.is_empty(),
        "{name}: {} pixels differ by over {tolerance}; first: {:?}",
        apart.len(),
        &apart[..apart.len().min(4)]
    );
    // A scene that draws nothing agrees with anything.
    assert!(
        ours.iter().any(|pixel| *pixel != [30, 40, 70]),
        "{name} painted nothing"
    );
}

fn stop(at: f32, color: Color) -> GradientStop {
    GradientStop { at, color }
}

#[test]
fn opaque_rectangles_are_identical() {
    agree(
        "rectangles",
        vec![
            quad(rect(4.0, 4.0, 40.0, 30.0), Color(200, 60, 60, 255), 0.0),
            quad(rect(50.0, 10.0, 30.0, 30.0), Color(60, 200, 60, 255), 0.0),
            quad(rect(30.0, 20.0, 40.0, 30.0), Color(60, 60, 200, 255), 0.0),
            quad(rect(90.0, 10.0, 20.0, 20.0), Color(220, 220, 90, 255), 0.0),
        ],
        RenderOptions::default(),
        0,
    );
}

#[test]
fn rounded_corners_agree_to_within_their_anti_aliasing() {
    agree(
        "rounded",
        vec![
            quad(rect(4.0, 4.0, 50.0, 40.0), Color(200, 60, 60, 255), 12.0),
            quad(rect(60.0, 4.0, 60.0, 30.0), Color(60, 200, 60, 255), 15.0),
            quad(rect(8.0, 52.0, 30.0, 30.0), Color(60, 60, 200, 255), 15.0),
            quad(
                rect(50.0, 50.0, 60.0, 12.0),
                Color(230, 230, 230, 255),
                100.0,
            ),
        ],
        RenderOptions::default(),
        48,
    );
}

#[test]
fn gradients_follow_the_ramp() {
    // The middle stop is 25 away from the line between the ends, and not in the
    // middle of the ramp, so a ramp that ignored it or moved it would show. The
    // steps are small, so that mixing sRGB values or light stays within 6.
    let ramp = vec![
        stop(0.0, Color(40, 90, 160, 255)),
        stop(0.4, Color(40, 120, 205, 255)),
        stop(1.0, Color(90, 150, 200, 255)),
    ];
    let gradient = |rect, from, to, radial| Primitive::Gradient {
        rect,
        radius: 0.0,
        from,
        to,
        stops: ramp.clone(),
        radial,
    };
    agree(
        "gradients",
        vec![
            gradient(
                rect(4.0, 4.0, 60.0, 40.0),
                point(0.0, 0.0),
                point(1.0, 1.0),
                false,
            ),
            gradient(
                rect(68.0, 4.0, 50.0, 50.0),
                point(0.5, 0.5),
                point(1.0, 0.5),
                true,
            ),
            gradient(
                rect(4.0, 56.0, 100.0, 30.0),
                point(1.0, 0.0),
                point(0.0, 0.0),
                false,
            ),
        ],
        RenderOptions::default(),
        8,
    );
}

#[test]
fn a_rounded_gradient_agrees_apart_from_its_anti_aliased_corners() {
    let ramp = vec![
        stop(0.0, Color(40, 90, 160, 255)),
        stop(1.0, Color(90, 150, 200, 255)),
    ];
    agree(
        "rounded_gradient",
        vec![Primitive::Gradient {
            rect: rect(8.0, 8.0, 80.0, 60.0),
            radius: 12.0,
            from: point(0.0, 0.0),
            to: point(1.0, 1.0),
            stops: ramp,
            radial: false,
        }],
        RenderOptions::default(),
        // The corner pixels blend a light ramp over the dark background, in sRGB
        // here and in light there.
        16,
    );
}

#[test]
fn shadows_are_close_to_the_gaussian() {
    let shadow = |rect, inset, spread: f32, offset| Primitive::Shadow {
        rect,
        radius: 6.0,
        color: Color(0, 0, 0, 80),
        blur: 4.0,
        spread,
        offset,
        inset,
    };
    agree(
        "shadows",
        vec![
            shadow(rect(10.0, 10.0, 40.0, 30.0), false, 0.0, point(2.0, 3.0)),
            shadow(rect(64.0, 8.0, 50.0, 34.0), false, 3.0, point(0.0, 0.0)),
            shadow(rect(10.0, 54.0, 50.0, 34.0), true, 0.0, point(0.0, 0.0)),
        ],
        RenderOptions::default(),
        // Black over blue is far apart in sRGB and in light: the profile is
        // the same, so the gap stays small next to the 80 of the colour.
        12,
    );
}

#[test]
fn a_shadow_sits_where_its_offset_and_spread_put_it_and_fades_by_its_blur() {
    let (blur, alpha) = (4.0f64, 160.0 / 255.0);
    // 40 by 30, moved by (2, 3) and grown by 3: x runs 29 to 75 and y 30 to 66.
    let primitive = Primitive::Shadow {
        rect: rect(30.0, 30.0, 40.0, 30.0),
        radius: 6.0,
        color: Color(0, 0, 0, 160),
        blur: blur as f32,
        spread: 3.0,
        offset: point(2.0, 3.0),
        inset: false,
    };
    let frame = embedded(&scene(vec![primitive]), RenderOptions::default());
    // Along the middle of each side, where the distance to the edge is exact,
    // a pixel is the background less the Gaussian's tail.
    for (name, line) in [
        (
            "left",
            (17..41)
                .map(|x| (x, 48, 29.0 - (f64::from(x) + 0.5)))
                .collect::<Vec<_>>(),
        ),
        (
            "right",
            (63..88)
                .map(|x| (x, 48, f64::from(x) + 0.5 - 75.0))
                .collect(),
        ),
        (
            "top",
            (18..42)
                .map(|y| (52, y, 30.0 - (f64::from(y) + 0.5)))
                .collect(),
        ),
        (
            "bottom",
            (54..79)
                .map(|y| (52, y, f64::from(y) + 0.5 - 66.0))
                .collect(),
        ),
    ] {
        for (x, y, outside) in line {
            let shade = alpha * 0.5 * libm::erfc(outside / (blur * core::f64::consts::SQRT_2));
            let got = frame[(y * WIDTH + x) as usize];
            for (channel, (&got, background)) in got.iter().zip([30.0, 40.0, 70.0]).enumerate() {
                let expected = background * (1.0 - shade);
                let gap = (f64::from(got) - expected).abs();
                assert!(
                    gap < 3.0,
                    "{name} ({x}, {y}) channel {channel}: {got} against {expected:.1}"
                );
            }
        }
    }
}

fn checker() -> Image {
    // 4x4: opaque colours with a translucent diagonal.
    checker_with(128)
}

/// The `checker`, with `diagonal` for the alpha of the texels on the diagonal.
fn checker_with(diagonal: u8) -> Image {
    let mut rgba = Vec::new();
    for y in 0..4u8 {
        for x in 0..4u8 {
            let alpha = if x == y { diagonal } else { 255 };
            rgba.extend([x * 80, y * 80, 255 - x * 40 - y * 40, alpha]);
        }
    }
    Image::from_rgba8(4, 4, rgba).unwrap()
}

#[test]
fn images_agree_at_their_own_size_and_scaled() {
    let whole = rect(0.0, 0.0, 4.0, 4.0);
    let draw = |image: &Image, at: Rect, source: Rect, tint, radius| Primitive::Image {
        rect: at,
        image: image.clone(),
        source,
        tint,
        radius,
    };
    let (translucent, opaque) = (checker(), checker_with(255));
    // At its own size: the same texels, and a translucent one blended in sRGB
    // values here and in light there.
    agree(
        "images_own",
        vec![draw(
            &translucent,
            rect(4.0, 4.0, 4.0, 4.0),
            whole,
            None,
            0.0,
        )],
        RenderOptions::default(),
        44,
    );
    // Scaled up, with a part of it, and mirrored. The filters of the two
    // renderers sample a little apart; `a_scaled_image_is_sampled_...` holds this
    // one to what a bilinear filter gives.
    agree(
        "images_scaled",
        vec![
            draw(&opaque, rect(16.0, 4.0, 32.0, 32.0), whole, None, 0.0),
            draw(
                &opaque,
                rect(56.0, 4.0, 32.0, 16.0),
                rect(1.0, 1.0, 2.0, 1.0),
                None,
                0.0,
            ),
            draw(
                &opaque,
                rect(96.0, 4.0, 24.0, 24.0),
                rect(4.0, 0.0, -4.0, 4.0),
                None,
                0.0,
            ),
        ],
        RenderOptions::default(),
        20,
    );
    // Tinted: the tint replaces the colours and keeps the alpha, which is blended
    // in light there. A translucent texel is where that shows.
    let tint = Some(Color(250, 200, 60, 255));
    agree(
        "images_tinted",
        vec![draw(
            &translucent,
            rect(16.0, 48.0, 32.0, 32.0),
            whole,
            tint,
            0.0,
        )],
        RenderOptions::default(),
        48,
    );
    // Rounded: the corners blend over the background.
    agree(
        "images_rounded",
        vec![draw(
            &opaque,
            rect(16.0, 48.0, 32.0, 32.0),
            whole,
            tint,
            8.0,
        )],
        RenderOptions::default(),
        62,
    );
    // At its own size and square, the pixels are the image's.
    let ours = embedded(
        &scene(vec![draw(
            &translucent,
            rect(4.0, 4.0, 4.0, 4.0),
            whole,
            None,
            0.0,
        )]),
        RenderOptions::default(),
    );
    assert_eq!(
        ours[(5 * WIDTH + 6) as usize],
        [160, 80, 135],
        "opaque texel (2, 1)"
    );
    // A tint takes the place of the colours.
    let tinted = embedded(
        &scene(vec![draw(
            &opaque,
            rect(4.0, 4.0, 4.0, 4.0),
            whole,
            tint,
            0.0,
        )]),
        RenderOptions::default(),
    );
    assert_eq!(
        tinted[(5 * WIDTH + 6) as usize],
        [250, 200, 60],
        "tinted texel (2, 1)"
    );
}

/// The `checker`'s texel colour with its alpha left out: at `(x, y)`, clamped to the picture.
fn texel(x: i32, y: i32) -> [f64; 3] {
    let (x, y) = (f64::from(x.clamp(0, 3)), f64::from(y.clamp(0, 3)));
    [x * 80.0, y * 80.0, 255.0 - x * 40.0 - y * 40.0]
}

/// Bilinear sampling of `texel`, as it should read the part `source` of the
/// image at the centre of pixel `(px, py)` of `at`: between the four texels
/// around the point, and never from outside `source`.
fn bilinear(at: Rect, source: Rect, (px, py): (u32, u32)) -> [f64; 3] {
    let point = |pixel: u32, from: f32, to: f32, start: f32, length: f32| {
        f64::from(start)
            + (f64::from(pixel) + 0.5 - f64::from(from)) / f64::from(to) * f64::from(length)
    };
    let u = point(px, at.x, at.width, source.x, source.width) - 0.5;
    let v = point(py, at.y, at.height, source.y, source.height) - 0.5;
    let span = |start: f32, length: f32| {
        (
            start.min(start + length).floor() as i32,
            start.max(start + length).ceil() as i32 - 1,
        )
    };
    let (x_span, y_span) = (span(source.x, source.width), span(source.y, source.height));
    let (left, top) = (u.floor() as i32, v.floor() as i32);
    let (across, down) = (u - f64::from(left), v - f64::from(top));
    let mut mixed = [0.0; 3];
    for (dx, dy, weight) in [
        (0, 0, (1.0 - across) * (1.0 - down)),
        (1, 0, across * (1.0 - down)),
        (0, 1, (1.0 - across) * down),
        (1, 1, across * down),
    ] {
        let from = texel(
            (left + dx).clamp(x_span.0, x_span.1),
            (top + dy).clamp(y_span.0, y_span.1),
        );
        for channel in 0..3 {
            mixed[channel] += weight * from[channel];
        }
    }
    mixed
}

#[test]
fn a_scaled_image_is_sampled_between_texel_centres_inside_its_source() {
    // Opaque, so that nothing but the sampling decides the colour.
    let image = checker_with(255);
    for (name, at, source) in [
        (
            "whole",
            rect(16.0, 4.0, 32.0, 32.0),
            rect(0.0, 0.0, 4.0, 4.0),
        ),
        (
            "a part",
            rect(56.0, 4.0, 32.0, 16.0),
            rect(1.0, 1.0, 2.0, 1.0),
        ),
        (
            "mirrored",
            rect(96.0, 4.0, 24.0, 24.0),
            rect(4.0, 0.0, -4.0, 4.0),
        ),
    ] {
        let primitive = Primitive::Image {
            rect: at,
            image: image.clone(),
            source,
            tint: None,
            radius: 0.0,
        };
        let frame = embedded(&scene(vec![primitive]), RenderOptions::default());
        for py in at.y as u32..(at.y + at.height) as u32 {
            for px in at.x as u32..(at.x + at.width) as u32 {
                let expected = bilinear(at, source, (px, py));
                let got = frame[(py * WIDTH + px) as usize];
                for channel in 0..3 {
                    assert!(
                        (f64::from(got[channel]) - expected[channel]).abs() < 2.0,
                        "{name} ({px}, {py}): {got:?} against {expected:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn nearest_sampling_keeps_texels_whole() {
    let primitives = vec![Primitive::Image {
        rect: rect(0.0, 0.0, 32.0, 32.0),
        image: checker(),
        source: rect(0.0, 0.0, 4.0, 4.0),
        tint: None,
        radius: 0.0,
    }];
    let nearest = embedded(
        &scene(primitives.clone()),
        RenderOptions {
            image_filter: ImageFilter::Nearest,
            ..RenderOptions::default()
        },
    );
    // Each texel is an 8x8 block of one colour.
    for block in 0..16u32 {
        let (bx, by) = (block % 4 * 8, block / 4 * 8);
        let first = nearest[(by * WIDTH + bx) as usize];
        for y in by..by + 8 {
            for x in bx..bx + 8 {
                assert_eq!(nearest[(y * WIDTH + x) as usize], first, "block {block}");
            }
        }
    }
    let smooth = embedded(&scene(primitives), RenderOptions::default());
    assert_ne!(nearest, smooth);
}

#[test]
fn groups_fade_and_move() {
    let content = || {
        vec![
            quad(rect(0.0, 0.0, 30.0, 30.0), Color(240, 240, 240, 255), 0.0),
            quad(rect(10.0, 10.0, 30.0, 30.0), Color(240, 80, 80, 255), 0.0),
        ]
    };
    let group = |bounds, opacity, transform| {
        let mut group = vec![Primitive::PushLayer {
            bounds,
            opacity,
            transform,
        }];
        group.extend(content());
        group.push(Primitive::PopLayer);
        group
    };
    let mut primitives = group(rect(0.0, 0.0, 40.0, 40.0), 1.0, Affine::translate(8.0, 8.0));
    primitives.extend(group(
        rect(0.0, 0.0, 40.0, 40.0),
        0.5,
        Affine::translate(60.0, 20.0),
    ));
    // A group cuts its content to its bounds.
    primitives.extend(group(
        rect(0.0, 0.0, 20.0, 20.0),
        1.0,
        Affine::translate(8.0, 52.0),
    ));
    // Faded groups are painted a primitive at a time, so where its parts
    // overlap the opacity shows twice; opaque ones are identical.
    agree(
        "groups",
        primitives,
        RenderOptions::default(),
        // Half of a light square over blue: the sRGB and light mixes are far apart.
        50,
    );
}

#[test]
fn clips_nest_and_cut_to_whole_pixels() {
    agree(
        "clips",
        vec![
            Primitive::PushClip(rect(10.4, 10.0, 80.0, 60.0)),
            Primitive::PushClip(rect(30.0, 5.5, 100.0, 40.0)),
            quad(rect(0.0, 0.0, 128.0, 96.0), Color(200, 100, 50, 255), 0.0),
            Primitive::PopClip,
            quad(rect(12.0, 50.0, 20.0, 40.0), Color(50, 100, 200, 255), 0.0),
            Primitive::PopClip,
        ],
        RenderOptions::default(),
        0,
    );
}

fn star() -> Path {
    let mut path = Path::new();
    let (cx, cy, outer, inner) = (32.0f32, 32.0f32, 28.0f32, 11.0f32);
    for step in 0..10 {
        let radius = if step % 2 == 0 { outer } else { inner };
        let angle = (step as f32 * 36.0 - 90.0).to_radians();
        let at = point(cx + radius * angle.cos(), cy + radius * angle.sin());
        if step == 0 {
            path.move_to(at);
        } else {
            path.line_to(at);
        }
    }
    path.close();
    path
}

#[test]
fn paths_fill_and_stroke_like_the_cpu_renderer() {
    let mut circle = Path::new();
    let k = 0.552_284_8 * 18.0;
    circle
        .move_to(point(108.0, 30.0))
        .cubic_to(
            point(108.0, 30.0 + k),
            point(90.0 + k, 48.0),
            point(90.0, 48.0),
        )
        .cubic_to(
            point(90.0 - k, 48.0),
            point(72.0, 30.0 + k),
            point(72.0, 30.0),
        )
        .cubic_to(
            point(72.0, 30.0 - k),
            point(90.0 - k, 12.0),
            point(90.0, 12.0),
        )
        .cubic_to(
            point(90.0 + k, 12.0),
            point(108.0, 30.0 - k),
            point(108.0, 30.0),
        )
        .close();
    let mut zigzag = Path::new();
    zigzag
        .move_to(point(70.0, 80.0))
        .line_to(point(85.0, 56.0))
        .line_to(point(100.0, 80.0))
        .quad_to(point(110.0, 56.0), point(122.0, 80.0));
    agree(
        "paths",
        vec![
            Primitive::Path {
                path: star(),
                fill: Some(Color(70, 100, 140, 255).into()),
                stroke: Some(Stroke {
                    width: 3.0,
                    color: Color(100, 80, 120, 255),
                    ..Stroke::default()
                }),
            },
            Primitive::Path {
                path: circle,
                fill: None,
                stroke: Some(Stroke {
                    width: 4.0,
                    color: Color(50, 80, 90, 255),
                    ..Stroke::default()
                }),
            },
            Primitive::Path {
                path: zigzag,
                fill: None,
                stroke: Some(Stroke {
                    width: 2.0,
                    color: Color(80, 80, 110, 255),
                    ..Stroke::default()
                }),
            },
        ],
        // Edges only, and thin lines are all edge. The colours are close to the
        // background and to each other: where an edge blends, sRGB values here
        // and light there are far apart for strong colours, and near for these.
        RenderOptions::default(),
        18,
    );
}

#[test]
fn the_fill_rule_decides_whether_an_inner_square_is_a_hole() {
    // Two squares wound the same way: the inner one is a hole only by even-odd.
    let mut nested = Path::new();
    for (at, size) in [(8.0, 48.0), (20.0, 24.0)] {
        nested
            .move_to(point(at, at))
            .line_to(point(at + size, at))
            .line_to(point(at + size, at + size))
            .line_to(point(at, at + size))
            .close();
    }
    let paint = |rule| Primitive::Path {
        path: nested.clone(),
        fill: Some(Fill {
            rule,
            ..Color(240, 200, 60, 255).into()
        }),
        stroke: None,
    };
    for (rule, middle) in [
        (FillRule::NonZero, [240, 200, 60]),
        (FillRule::EvenOdd, [30, 40, 70]),
    ] {
        // Whole pixels only, so the two renderers are identical.
        agree("fill_rule", vec![paint(rule)], RenderOptions::default(), 0);
        let frame = embedded(&scene(vec![paint(rule)]), RenderOptions::default());
        assert_eq!(frame[(30 * WIDTH + 30) as usize], middle, "{rule:?}");
        assert_eq!(
            frame[(12 * WIDTH + 12) as usize],
            [240, 200, 60],
            "{rule:?}"
        );
    }
}

#[test]
fn text_lands_in_the_cells_the_measurer_gave() {
    use glassmere_scene::{TextMeasurer, TextStyle};
    let style = TextStyle {
        font_size: 13.0,
        ..TextStyle::default()
    };
    let mut measurer = EmbeddedMeasurer::default();
    let size = measurer.measure_styled("Hello", &style, None);
    assert_eq!(size, Size::new(30.0, 13.0));
    let primitive = Primitive::StyledText {
        rect: rect(10.0, 10.0, size.width, size.height),
        text: "Hello".into(),
        style,
        color: Color::WHITE,
    };
    let frame = embedded(&scene(vec![primitive]), RenderOptions::default());
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let inside = (10..40).contains(&x) && (10..23).contains(&y);
            if !inside {
                assert_eq!(frame[(y * WIDTH + x) as usize], [30, 40, 70], "({x}, {y})");
            }
        }
    }
    let ink = (10..23)
        .flat_map(|y| (10..40).map(move |x| (x, y)))
        .filter(|&(x, y)| frame[(y * WIDTH + x) as usize] == [255, 255, 255])
        .count();
    assert!(ink > 30, "{ink}");
}

#[test]
fn square_quads_that_abut_leave_no_seam() {
    let white = Color(255, 255, 255, 255);
    // Edges that meet in the middle of a pixel, down and across.
    let primitives = (0..3)
        .map(|n| quad(rect(2.0, 2.5 + n as f32 * 9.0, 10.0, 9.0), white, 0.0))
        .chain((0..3).map(|n| quad(rect(20.5 + n as f32 * 9.0, 2.0, 9.0, 10.0), white, 0.0)))
        .collect();
    let pixels = embedded(&scene(primitives), RenderOptions::default());
    let at = |x: u32, y: u32| pixels[(y * WIDTH + x) as usize];
    for y in 4..28 {
        assert_eq!(at(5, y), [255; 3], "row {y}");
    }
    for x in 22..46 {
        assert_eq!(at(x, 5), [255; 3], "column {x}");
    }
}

/// The origin a path without a leading move starts at is none of its points,
/// and what it encloses can be all that a clip shows.
#[test]
fn a_path_without_a_leading_move_shows_in_a_clip_its_points_miss() {
    let mut path = Path::new();
    path.line_to(point(10.0, 90.0)).line_to(point(90.0, 60.0));
    let scene = scene(vec![
        Primitive::PushClip(rect(0.0, 0.0, 40.0, 40.0)),
        Primitive::Path {
            path,
            fill: Some(Color(250, 200, 10, 255).into()),
            stroke: None,
        },
        Primitive::PopClip,
    ]);
    let pixels = embedded(&scene, RenderOptions::default());
    assert_eq!(pixels[(20 * WIDTH + 5) as usize], [250, 200, 10]);
}
