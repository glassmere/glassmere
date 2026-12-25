//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::*;
use crate::{Gray8, Rgb565, Rgb888};
use alloc::{format, vec};
use glassmere_scene::{Corners, Size, TextWrap};

fn scene(primitives: Vec<Primitive>) -> Scene {
    Scene {
        size: Size::new(40.0, 20.0),
        primitives,
    }
}

fn quad(x: f32, y: f32, width: f32, height: f32, color: Color, radius: f32) -> Primitive {
    Primitive::Quad {
        rect: Rect {
            x,
            y,
            width,
            height,
        },
        color,
        radius,
    }
}

fn draw(primitives: Vec<Primitive>) -> Vec<Rgb888> {
    let mut pixels = vec![Rgb888::default(); 40 * 20];
    let mut target = Framebuffer::new(&mut pixels, 40, 20);
    EmbeddedRenderer::default().render(&scene(primitives), &mut target, Some(Color::WHITE));
    pixels
}

fn at(pixels: &[Rgb888], x: usize, y: usize) -> [u8; 3] {
    pixels[y * 40 + x].0
}

const RED: Color = Color(255, 0, 0, 255);

#[test]
fn an_opaque_quad_is_exact_and_stays_inside_its_clip() {
    let pixels = draw(vec![
        Primitive::PushClip(Rect {
            x: 5.0,
            y: 5.0,
            width: 10.0,
            height: 5.0,
        }),
        quad(0.0, 0.0, 40.0, 20.0, RED, 0.0),
        Primitive::PopClip,
    ]);
    for y in 0..20 {
        for x in 0..40 {
            let inside = (5..15).contains(&x) && (5..10).contains(&y);
            assert_eq!(
                at(&pixels, x, y),
                if inside { [255, 0, 0] } else { [255; 3] },
                "({x}, {y})"
            );
        }
    }
}

#[test]
fn a_rounded_quad_is_round_at_the_corners_with_a_radius_and_a_quad_when_they_are_equal() {
    let rect = Rect {
        x: 2.0,
        y: 2.0,
        width: 30.0,
        height: 16.0,
    };
    let rounded = |corners| Primitive::RoundedQuad {
        rect,
        color: RED,
        corners,
    };
    let header = draw(vec![rounded(Corners::top(8.0))]);
    // The top corners give way and the bottom ones are square.
    assert_eq!(at(&header, 2, 2), [255; 3]);
    assert_eq!(at(&header, 31, 2), [255; 3]);
    assert_eq!(at(&header, 2, 17), [255, 0, 0]);
    assert_eq!(at(&header, 31, 17), [255, 0, 0]);
    assert_eq!(at(&header, 16, 2), [255, 0, 0]);
    // Four equal corners are the quad of that radius, pixel for pixel.
    for radius in [0.0, 5.0, 40.0] {
        let quad = draw(vec![quad(2.0, 2.0, 30.0, 16.0, RED, radius)]);
        assert_eq!(draw(vec![rounded(Corners::all(radius))]), quad, "{radius}");
    }
}

#[test]
fn a_hairline_blends_by_its_coverage_and_a_wider_quad_takes_whole_pixels() {
    let pixels = draw(vec![quad(2.5, 2.0, 0.5, 2.0, Color(0, 0, 0, 255), 0.0)]);
    assert_eq!(at(&pixels, 2, 2), [127, 127, 127]);
    assert_eq!(at(&pixels, 3, 2), [255; 3]);
    let pixels = draw(vec![quad(2.5, 2.0, 4.0, 2.0, Color(0, 0, 0, 255), 0.0)]);
    assert_eq!(at(&pixels, 2, 2), [0, 0, 0]);
    assert_eq!(at(&pixels, 5, 2), [0, 0, 0]);
    assert_eq!(at(&pixels, 6, 2), [255; 3]);
    // A translucent colour blends the same way.
    let pixels = draw(vec![quad(0.0, 0.0, 4.0, 4.0, Color(0, 0, 0, 128), 0.0)]);
    assert_eq!(at(&pixels, 1, 1), [127, 127, 127]);
}

#[test]
fn rounded_corners_are_cut_and_the_sides_are_not() {
    let pixels = draw(vec![quad(0.0, 0.0, 20.0, 20.0, RED, 8.0)]);
    assert_eq!(at(&pixels, 0, 0), [255; 3], "the very corner stays clear");
    let soft = at(&pixels, 2, 2);
    assert!(soft[1] > 0 && soft[1] < 255, "{soft:?}");
    assert_eq!(at(&pixels, 10, 0), [255, 0, 0]);
    assert_eq!(at(&pixels, 0, 10), [255, 0, 0]);
    assert_eq!(at(&pixels, 10, 10), [255, 0, 0]);
}

#[test]
fn a_group_fades_and_moves_what_is_inside_it() {
    let pixels = draw(vec![
        Primitive::PushLayer {
            bounds: Rect {
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: 10.0,
            },
            opacity: 0.5,
            transform: Affine::translate(20.0, 5.0),
        },
        quad(0.0, 0.0, 10.0, 10.0, Color(0, 0, 0, 255), 0.0),
        Primitive::PopLayer,
        quad(0.0, 15.0, 4.0, 4.0, RED, 0.0),
    ]);
    assert_eq!(at(&pixels, 0, 0), [255; 3], "nothing is left where it was");
    assert_eq!(at(&pixels, 20, 5), [127, 127, 127]);
    assert_eq!(at(&pixels, 29, 14), [127, 127, 127]);
    assert_eq!(at(&pixels, 30, 5), [255; 3], "the group's bounds clip it");
    assert_eq!(
        at(&pixels, 1, 16),
        [255, 0, 0],
        "opacity ends with the group"
    );
}

#[test]
fn groups_nest_and_unbalanced_pops_are_harmless() {
    let layer = |opacity| Primitive::PushLayer {
        bounds: Rect {
            x: 0.0,
            y: 0.0,
            width: 40.0,
            height: 20.0,
        },
        opacity,
        transform: Affine::IDENTITY,
    };
    let pixels = draw(vec![
        Primitive::PopClip,
        Primitive::PopLayer,
        layer(0.5),
        layer(0.5),
        Primitive::PopClip,
        quad(0.0, 0.0, 4.0, 4.0, Color(0, 0, 0, 255), 0.0),
        Primitive::PopLayer,
        quad(10.0, 0.0, 4.0, 4.0, Color(0, 0, 0, 255), 0.0),
        Primitive::PopLayer,
        quad(20.0, 0.0, 4.0, 4.0, Color(0, 0, 0, 255), 0.0),
    ]);
    // A quarter, a half, then everything.
    assert_eq!(at(&pixels, 1, 1), [191; 3]);
    assert_eq!(at(&pixels, 11, 1), [127; 3]);
    assert_eq!(at(&pixels, 21, 1), [0; 3]);
}

#[test]
fn a_group_cannot_pop_a_clip_pushed_outside_it() {
    let rect = |width, height| Rect {
        x: 0.0,
        y: 0.0,
        width,
        height,
    };
    let pixels = draw(vec![
        // Everything above row 10, and in a group of everything left of column 20.
        Primitive::PushClip(rect(40.0, 10.0)),
        Primitive::PushLayer {
            bounds: rect(20.0, 20.0),
            opacity: 1.0,
            transform: Affine::IDENTITY,
        },
        // Nothing was pushed in the group, so this ends nothing.
        Primitive::PopClip,
        quad(0.0, 0.0, 40.0, 20.0, RED, 0.0),
        Primitive::PopLayer,
        // The clip from before the group is back, and still holds.
        quad(0.0, 10.0, 40.0, 10.0, RED, 0.0),
        Primitive::PopClip,
        quad(30.0, 12.0, 4.0, 4.0, RED, 0.0),
    ]);
    assert_eq!(at(&pixels, 15, 5), [255, 0, 0]);
    assert_eq!(at(&pixels, 25, 5), [255; 3], "the group's bounds still cut");
    assert_eq!(
        at(&pixels, 15, 15),
        [255; 3],
        "the clip outside the group still cuts"
    );
    assert_eq!(at(&pixels, 25, 15), [255; 3], "and after the group");
    assert_eq!(at(&pixels, 31, 13), [255, 0, 0], "and ends at its own pop");
}

#[test]
fn a_turned_group_is_drawn_untransformed() {
    let pixels = draw(vec![
        Primitive::PushLayer {
            bounds: Rect {
                x: 0.0,
                y: 0.0,
                width: 40.0,
                height: 20.0,
            },
            opacity: 1.0,
            transform: Affine::rotate(45.0),
        },
        quad(0.0, 0.0, 4.0, 4.0, RED, 0.0),
        Primitive::PopLayer,
    ]);
    assert_eq!(at(&pixels, 1, 1), [255, 0, 0]);
}

#[test]
fn text_paints_ink_in_its_rectangle_and_nowhere_else() {
    let style = TextStyle {
        font_size: 13.0,
        wrap: TextWrap::Word,
        ..TextStyle::default()
    };
    let rect = Rect {
        x: 3.0,
        y: 0.0,
        width: 18.0,
        height: 26.0,
    };
    let pixels = draw(vec![Primitive::StyledText {
        rect,
        text: "ab cd".into(),
        style,
        color: Color(0, 0, 255, 255),
    }]);
    let inked: Vec<(usize, usize)> = (0..20)
        .flat_map(|y| (0..40).map(move |x| (x, y)))
        .filter(|&(x, y)| at(&pixels, x, y) != [255; 3])
        .collect();
    assert!(inked.len() > 10);
    // Three cells wide, so "ab " and "cd" are two lines of the 13 pixel face.
    assert!(
        inked
            .iter()
            .all(|&(x, y)| (3..21).contains(&x) && (0..20).contains(&y))
    );
    assert!(inked.iter().any(|&(_, y)| y < 13), "the first line");
    assert!(inked.iter().any(|&(_, y)| y >= 13), "the second line");
    assert!(inked.iter().all(|&(x, y)| at(&pixels, x, y) == [0, 0, 255]));
}

#[test]
fn a_character_the_font_lacks_is_a_box_and_a_space_is_nothing() {
    let draw_text = |text: &str| {
        let mut pixels = vec![Gray8(255); 40 * 20];
        let mut target = Framebuffer::new(&mut pixels, 40, 20);
        let primitive = Primitive::Text {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 40.0,
                height: 20.0,
            },
            text: text.into(),
            font_size: 13.0,
            color: Color(0, 0, 0, 255),
        };
        EmbeddedRenderer::default().render(&scene(vec![primitive]), &mut target, None);
        pixels.iter().filter(|pixel| pixel.0 != 255).count()
    };
    assert_eq!(draw_text("   "), 0);
    assert_eq!(draw_text("\t"), 0);
    // 5 wide and 9 tall: 2 * 5 + 2 * 7 pixels.
    assert_eq!(draw_text("\u{4e2d}"), 24);
}

#[test]
fn rich_text_takes_colours_and_weights_from_its_spans() {
    let mut pixels = vec![Rgb565::default(); 40 * 20];
    let mut target = Framebuffer::new(&mut pixels, 40, 20);
    let spans = vec![
        TextSpan::new("I").color(Color(255, 0, 0, 255)),
        TextSpan::new("I").weight(700).color(Color(0, 255, 0, 255)),
    ];
    let primitive = Primitive::RichText {
        rect: Rect {
            x: 0.0,
            y: 0.0,
            width: 40.0,
            height: 20.0,
        },
        spans,
        style: TextStyle {
            font_size: 13.0,
            ..TextStyle::default()
        },
        color: Color::WHITE,
    };
    EmbeddedRenderer::default().render(
        &scene(vec![primitive]),
        &mut target,
        Some(Color(0, 0, 0, 255)),
    );
    let ink = |from: i32, to: i32, wanted: [u8; 3]| {
        (0..20)
            .flat_map(|y| (from..to).map(move |x| (x, y)))
            .filter(|&(x, y)| target.pixel(x, y).unwrap().to_rgb() == wanted)
            .count()
    };
    let (red, green) = (ink(0, 6, [255, 0, 0]), ink(6, 12, [0, 255, 0]));
    assert!(red > 10, "{red}");
    assert!(green > red, "bold has more ink: {green} against {red}");
    assert_eq!(ink(0, 6, [0, 255, 0]) + ink(6, 12, [255, 0, 0]), 0);
}

#[test]
fn shadows_darken_outside_a_box_and_can_be_turned_off() {
    let shadow = |inset| Primitive::Shadow {
        rect: Rect {
            x: 12.0,
            y: 6.0,
            width: 16.0,
            height: 8.0,
        },
        radius: 2.0,
        color: Color(0, 0, 0, 255),
        blur: 2.0,
        spread: 0.0,
        offset: Point { x: 0.0, y: 0.0 },
        inset,
    };
    let pixels = draw(vec![shadow(false)]);
    // Inside it is the colour, at the edge half of it and far out nothing.
    assert!(at(&pixels, 20, 10)[0] < 16, "{:?}", at(&pixels, 20, 10));
    let edge = at(&pixels, 12, 10)[0];
    assert!((80..160).contains(&edge), "{edge}");
    assert_eq!(at(&pixels, 2, 10), [255; 3]);
    let mut pixels = vec![Rgb888::default(); 40 * 20];
    let mut target = Framebuffer::new(&mut pixels, 40, 20);
    let mut renderer = EmbeddedRenderer::default();
    renderer.options.shadows = false;
    renderer.render(&scene(vec![shadow(false)]), &mut target, Some(Color::WHITE));
    assert!(pixels.iter().all(|pixel| pixel.0 == [255; 3]));
    // An inset shadow darkens the inside's edge and nothing outside it.
    let pixels = draw(vec![shadow(true)]);
    assert!(at(&pixels, 20, 10)[0] > 240);
    assert!(at(&pixels, 12, 10)[0] < 200);
    assert_eq!(at(&pixels, 6, 10), [255; 3]);
}

#[test]
fn a_gradient_runs_from_one_colour_to_the_other() {
    let stop = |at, color| GradientStop { at, color };
    let pixels = draw(vec![Primitive::Gradient {
        rect: Rect {
            x: 0.0,
            y: 0.0,
            width: 40.0,
            height: 10.0,
        },
        radius: 0.0,
        from: Point { x: 0.0, y: 0.0 },
        to: Point { x: 1.0, y: 0.0 },
        stops: vec![
            stop(0.0, Color(0, 0, 0, 255)),
            stop(1.0, Color(255, 255, 255, 255)),
        ],
        radial: false,
    }]);
    let shades: Vec<u8> = (0..40).map(|x| at(&pixels, x, 4)[0]).collect();
    assert!(shades.windows(2).all(|pair| pair[0] <= pair[1]));
    assert!(shades[0] < 10 && shades[39] > 245, "{shades:?}");
    assert!((i32::from(shades[20]) - 130).abs() < 8);
    assert_eq!(at(&pixels, 5, 15), [255; 3], "below the rectangle");
}

#[test]
fn an_image_is_drawn_at_its_size_tinted_and_scaled() {
    // 2x1: red, then translucent blue.
    let image = Image::from_rgba8(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 128]).unwrap();
    let source = Rect {
        x: 0.0,
        y: 0.0,
        width: 2.0,
        height: 1.0,
    };
    let draw_image = |width: f32, tint, filter| {
        let mut pixels = vec![Rgb888::default(); 40 * 20];
        let mut target = Framebuffer::new(&mut pixels, 40, 20);
        let mut renderer = EmbeddedRenderer::default();
        renderer.options.image_filter = filter;
        renderer.render(
            &scene(vec![Primitive::Image {
                rect: Rect {
                    x: 4.0,
                    y: 3.0,
                    width,
                    height: 1.0 * width / 2.0,
                },
                image: image.clone(),
                source,
                tint,
                radius: 0.0,
            }]),
            &mut target,
            Some(Color::WHITE),
        );
        pixels
    };
    let plain = draw_image(2.0, None, ImageFilter::Bilinear);
    assert_eq!(at(&plain, 4, 3), [255, 0, 0]);
    assert_eq!(at(&plain, 5, 3), [127, 127, 255]);
    assert_eq!(at(&plain, 6, 3), [255; 3]);
    // Four times larger and nearest: each texel becomes a block.
    let blocky = draw_image(8.0, None, ImageFilter::Nearest);
    assert_eq!(at(&blocky, 7, 6), [255, 0, 0]);
    assert_eq!(at(&blocky, 8, 6), [127, 127, 255]);
    // Bilinear is between at the seam.
    let smooth = draw_image(8.0, None, ImageFilter::Bilinear);
    let seam = at(&smooth, 8, 5);
    assert!(seam[0] > 127 && seam[0] < 255 && seam[1] < 200, "{seam:?}");
    // A tint keeps the alpha and replaces the colour.
    let tinted = draw_image(2.0, Some(Color(0, 128, 0, 255)), ImageFilter::Nearest);
    assert_eq!(at(&tinted, 4, 3), [0, 128, 0]);
    assert_eq!(at(&tinted, 5, 3), [127, 191, 127]);
}

#[test]
fn an_image_drawn_without_smoothing_is_sampled_at_the_nearest_texel() {
    let image = Image::from_rgba8(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
    let draw = |image: Image, filter| {
        let mut pixels = vec![Rgb888::default(); 40 * 20];
        let mut target = Framebuffer::new(&mut pixels, 40, 20);
        let mut renderer = EmbeddedRenderer::default();
        renderer.options.image_filter = filter;
        renderer.render(
            &scene(vec![Primitive::Image {
                rect: Rect {
                    x: 4.0,
                    y: 3.0,
                    width: 8.0,
                    height: 4.0,
                },
                image,
                source: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 2.0,
                    height: 1.0,
                },
                tint: None,
                radius: 0.0,
            }]),
            &mut target,
            Some(Color::WHITE),
        );
        pixels
    };
    // The image's own setting wins over the renderer's bilinear default.
    assert_eq!(
        draw(image.clone().smooth(false), ImageFilter::Bilinear),
        draw(image.clone(), ImageFilter::Nearest)
    );
    assert_ne!(
        draw(image.clone(), ImageFilter::Bilinear),
        draw(image, ImageFilter::Nearest)
    );
}

#[test]
fn filled_and_stroked_paths_are_painted_in_that_order() {
    let mut path = Path::new();
    path.move_to(Point { x: 5.0, y: 5.0 })
        .line_to(Point { x: 15.0, y: 5.0 })
        .line_to(Point { x: 15.0, y: 15.0 })
        .line_to(Point { x: 5.0, y: 15.0 })
        .close();
    let pixels = draw(vec![Primitive::Path {
        path,
        fill: Some(Color(0, 255, 0, 255).into()),
        stroke: Some(Stroke {
            width: 2.0,
            color: RED,
            ..Stroke::default()
        }),
    }]);
    assert_eq!(at(&pixels, 10, 10), [0, 255, 0]);
    assert_eq!(
        at(&pixels, 5, 10),
        [255, 0, 0],
        "the stroke is over the fill"
    );
    assert_eq!(at(&pixels, 14, 10), [255, 0, 0]);
    assert_eq!(at(&pixels, 2, 10), [255; 3]);
    assert_eq!(at(&pixels, 10, 17), [255; 3]);
}

#[test]
fn a_path_outside_the_clip_is_not_turned_into_edges() {
    let mut path = Path::new();
    path.move_to(Point { x: 100.0, y: 5.0 })
        .line_to(Point { x: 120.0, y: 5.0 })
        .line_to(Point { x: 110.0, y: 15.0 })
        .close();
    let mut pixels = vec![Rgb888::default(); 40 * 20];
    let mut target = Framebuffer::new(&mut pixels, 40, 20);
    let mut renderer = EmbeddedRenderer::default();
    let primitive = Primitive::Path {
        path,
        fill: Some(RED.into()),
        stroke: Some(Stroke {
            width: 2.0,
            color: RED,
            ..Stroke::default()
        }),
    };
    renderer.render(&scene(vec![primitive]), &mut target, Some(Color::WHITE));
    assert!(renderer.path.bounds().is_empty());
}

#[test]
fn a_mitre_that_starts_outside_the_clip_is_drawn_up_to_the_miter_limit() {
    // A corner at x = 25 that turns back on itself, drawn as a spike about
    // 16 pixels long: it ends at x = 41, past the points of the path.
    let mut path = Path::new();
    path.move_to(Point { x: 5.0, y: 10.0 })
        .line_to(Point { x: 25.0, y: 10.0 })
        .line_to(Point { x: 15.3, y: 12.4 });
    let pixels = draw(vec![
        Primitive::PushClip(Rect {
            x: 36.0,
            y: 0.0,
            width: 4.0,
            height: 20.0,
        }),
        Primitive::Path {
            path,
            fill: None,
            stroke: Some(Stroke {
                width: 4.0,
                color: RED,
                miter_limit: 10.0,
                ..Stroke::default()
            }),
        },
        Primitive::PopClip,
    ]);
    assert_ne!(at(&pixels, 37, 8), [255; 3], "the spike is inside the clip");
}

#[test]
fn a_buffer_placed_elsewhere_gets_the_part_of_the_scene_that_falls_in_it() {
    let mut pixels = vec![Rgb888::default(); 10 * 5];
    let mut target = Framebuffer::new(&mut pixels, 10, 5).at(8, 3);
    EmbeddedRenderer::default().render(
        &scene(vec![quad(0.0, 0.0, 40.0, 6.0, RED, 0.0)]),
        &mut target,
        Some(Color::WHITE),
    );
    // The quad ends at screen row 6, which is row 3 of the buffer.
    assert_eq!(target.pixel(8, 3), Some(Rgb888([255, 0, 0])));
    assert_eq!(target.pixel(17, 5), Some(Rgb888([255, 0, 0])));
    assert_eq!(target.pixel(8, 6), Some(Rgb888([255; 3])));
    assert_eq!(target.pixel(17, 7), Some(Rgb888([255; 3])));
    assert_eq!(target.pixel(7, 3), None);
}

#[test]
fn things_that_are_not_numbers_are_skipped() {
    let nan = f32::NAN;
    let pixels = draw(vec![
        quad(nan, 0.0, 10.0, 10.0, RED, 0.0),
        quad(0.0, 0.0, 10.0, 10.0, RED, nan),
        Primitive::PushClip(Rect {
            x: nan,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        }),
        quad(30.0, 10.0, 10.0, 10.0, RED, 0.0),
        Primitive::PopClip,
        Primitive::Shadow {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: nan,
                height: 5.0,
            },
            radius: 0.0,
            color: RED,
            blur: nan,
            spread: 0.0,
            offset: Point { x: 0.0, y: 0.0 },
            inset: false,
        },
    ]);
    // The second quad is drawn with square corners; nothing else is.
    assert_eq!(at(&pixels, 5, 5), [255, 0, 0]);
    assert_eq!(at(&pixels, 35, 15), [255; 3]);
}

const NOT_FINITE: [f32; 3] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// Draws `primitive` alone and wants the white it was drawn on.
fn still_white(what: &str, primitive: Primitive) {
    let pixels = draw(vec![primitive]);
    assert!(pixels.iter().all(|pixel| pixel.0 == [255; 3]), "{what}");
}

#[test]
fn a_shadow_with_a_number_that_is_not_finite_leaves_the_picture_alone() {
    for bad in NOT_FINITE {
        // A shadow that is outer or inset, with each number that shapes it.
        for inset in [false, true] {
            let shadow = |rect, radius, spread, offset: (f32, f32)| Primitive::Shadow {
                rect,
                radius,
                color: Color(0, 0, 0, 255),
                blur: 2.0,
                spread,
                offset: Point {
                    x: offset.0,
                    y: offset.1,
                },
                inset,
            };
            let at = rect(12.0, 6.0, 16.0, 8.0);
            let cases = [
                ("x", shadow(rect(bad, 6.0, 16.0, 8.0), 2.0, 0.0, (0.0, 0.0))),
                (
                    "y",
                    shadow(rect(12.0, bad, 16.0, 8.0), 2.0, 0.0, (0.0, 0.0)),
                ),
                (
                    "width",
                    shadow(rect(12.0, 6.0, bad, 8.0), 2.0, 0.0, (0.0, 0.0)),
                ),
                (
                    "height",
                    shadow(rect(12.0, 6.0, 16.0, bad), 2.0, 0.0, (0.0, 0.0)),
                ),
                ("radius", shadow(at, bad, 0.0, (0.0, 0.0))),
                ("spread", shadow(at, 2.0, bad, (0.0, 0.0))),
                ("offset x", shadow(at, 2.0, 0.0, (bad, 0.0))),
                ("offset y", shadow(at, 2.0, 0.0, (0.0, bad))),
            ];
            for (what, primitive) in cases {
                still_white(&format!("{bad} shadow {what}, inset {inset}"), primitive);
            }
        }
    }
}

#[test]
fn a_gradient_or_an_image_with_a_number_that_is_not_finite_leaves_the_picture_alone() {
    let image = Image::from_rgba8(2, 2, [0, 0, 0, 255].repeat(4)).unwrap();
    let stop = |at, color| GradientStop { at, color };
    for bad in NOT_FINITE {
        for radial in [false, true] {
            for (what, area) in [
                ("x", rect(bad, 2.0, 20.0, 10.0)),
                ("width", rect(2.0, 2.0, bad, 10.0)),
            ] {
                still_white(
                    &format!("{bad} gradient {what}, radial {radial}"),
                    Primitive::Gradient {
                        rect: area,
                        radius: 0.0,
                        from: Point { x: 0.0, y: 0.0 },
                        to: Point { x: 1.0, y: 1.0 },
                        stops: vec![stop(0.0, RED), stop(1.0, RED)],
                        radial,
                    },
                );
            }
        }
        for (what, area, source) in [
            ("x", rect(bad, 2.0, 10.0, 10.0), rect(0.0, 0.0, 2.0, 2.0)),
            (
                "source x",
                rect(2.0, 2.0, 10.0, 10.0),
                rect(bad, 0.0, 2.0, 2.0),
            ),
            (
                "source width",
                rect(2.0, 2.0, 10.0, 10.0),
                rect(0.0, 0.0, bad, 2.0),
            ),
        ] {
            still_white(
                &format!("{bad} image {what}"),
                Primitive::Image {
                    rect: area,
                    image: image.clone(),
                    source,
                    tint: None,
                    radius: 0.0,
                },
            );
        }
    }
}

#[test]
fn a_path_or_text_with_a_number_that_is_not_finite_leaves_the_picture_alone() {
    for bad in NOT_FINITE {
        let mut path = Path::new();
        path.move_to(Point { x: 2.0, y: 2.0 })
            .line_to(Point { x: bad, y: 2.0 })
            .line_to(Point { x: 10.0, y: 10.0 })
            .close();
        still_white(
            &format!("{bad} path"),
            Primitive::Path {
                path,
                fill: Some(RED.into()),
                stroke: Some(Stroke {
                    width: 2.0,
                    color: RED,
                    ..Stroke::default()
                }),
            },
        );
        for (what, area) in [
            ("x", rect(bad, 0.0, 30.0, 18.0)),
            ("width", rect(0.0, 0.0, bad, 18.0)),
        ] {
            still_white(
                &format!("{bad} text {what}"),
                Primitive::Text {
                    rect: area,
                    text: "ab".into(),
                    font_size: 13.0,
                    color: Color(0, 0, 0, 255),
                },
            );
        }
    }
}

#[test]
fn characters_that_are_never_seen_draw_nothing() {
    let text = |text: &str| {
        draw(vec![Primitive::Text {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 40.0,
                height: 13.0,
            },
            text: text.into(),
            font_size: 13.0,
            color: RED,
        }])
    };
    let plain = text("ab");
    // A byte order mark, direction marks and isolates, a soft hyphen, a zero
    // width space and a mark with nothing before it.
    for hidden in [
        '\u{feff}', '\u{200b}', '\u{200e}', '\u{200f}', '\u{202c}', '\u{2068}', '\u{2069}',
        '\u{ad}', '\u{301}',
    ] {
        assert_eq!(text(&format!("ab{hidden}")), plain, "{hidden:?} after");
        assert_eq!(text(&format!("{hidden}")), draw(vec![]), "{hidden:?} alone");
    }
}

#[test]
fn a_source_rectangle_far_outside_the_image_samples_its_edge() {
    let image = Image::from_rgba8(2, 2, vec![255; 16]).unwrap();
    for x in [3.0e9, -3.0e9] {
        let pixels = draw(vec![Primitive::Image {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 4.0,
                height: 4.0,
            },
            image: image.clone(),
            source: Rect {
                x,
                y: x,
                width: 2.0,
                height: 2.0,
            },
            tint: Some(RED),
            radius: 0.0,
        }]);
        assert_eq!(at(&pixels, 1, 1), [255, 0, 0]);
    }
}
