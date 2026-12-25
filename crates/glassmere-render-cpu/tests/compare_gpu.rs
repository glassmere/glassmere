//! The two renderers on the same scene. They are not meant to agree to the
//! bit: the GPU feathers the rounded edges of quads and filters resampled
//! images in linear light, the CPU covers them exactly and filters on sRGB-encoded
//! values. They are meant to draw the same picture, and this states how close
//! that is.
use glassmere_render_cpu::CpuRenderer;
use glassmere_render_wgpu::Renderer;
use glassmere_scene::{
    Affine, Brush, Cap, Color, Corners, Dash, Fill, FillRule, GradientStop, Image, Join, Path,
    Point, Primitive, Rect, Scene, Size, Stroke, TextStyle, VectorImage,
};
use glassmere_text::TextSystem;

const SIDE: u32 = 256;

fn fonts() -> TextSystem {
    TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()])
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

struct Rings;
impl VectorImage for Rings {
    fn size(&self) -> Size {
        Size::new(32.0, 32.0)
    }
    fn rasterize(&self, width: u32, height: u32) -> Vec<u8> {
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let (dx, dy) = (
                    x as f32 / width as f32 - 0.5,
                    y as f32 / height as f32 - 0.5,
                );
                let ring = ((dx.hypot(dy) * 16.0) as u32).is_multiple_of(2);
                pixels.extend(if ring { [200, 60, 20, 255] } else { [0; 4] });
            }
        }
        pixels
    }
}

/// A dark page with everything a scene can hold.
fn scene() -> Scene {
    // Opaque at the top and nearly clear at the bottom, so that translucent
    // pixels are laid over the page as well as over the card.
    let mut gradient = Vec::new();
    for y in 0..16u32 {
        for x in 0..16u32 {
            gradient.extend([(x * 16) as u8, (y * 16) as u8, 160, (255 - y * 16) as u8]);
        }
    }
    let photo = Image::from_rgba8(16, 16, gradient).unwrap();
    let style = TextStyle {
        font_size: 15.0,
        ..TextStyle::default()
    };
    let mut primitives = vec![
        Primitive::Quad {
            rect: rect(8.0, 8.0, 120.0, 60.0),
            color: Color::rgb(24, 35, 49),
            radius: 10.0,
        },
        Primitive::StyledText {
            rect: rect(16.0, 14.0, 110.0, 20.0),
            text: "Renderers".into(),
            style: style.clone(),
            color: Color::rgb(230, 237, 243),
        },
        Primitive::Text {
            rect: rect(16.0, 38.0, 110.0, 20.0),
            text: "agree 0123".into(),
            font_size: 13.0,
            color: Color::rgb(103, 232, 206),
        },
        Primitive::Quad {
            rect: rect(100.0, 40.0, 60.0, 60.0),
            color: Color(103, 232, 206, 140),
            radius: 30.0,
        },
        Primitive::Image {
            rect: rect(140.0, 8.0, 56.0, 40.0),
            image: photo.clone(),
            source: rect(0.0, 0.0, 16.0, 16.0),
            tint: None,
            radius: 8.0,
        },
        Primitive::Image {
            rect: rect(8.0, 80.0, 48.0, 48.0),
            image: Image::from_vector(Rings),
            source: rect(0.0, 0.0, 32.0, 32.0),
            tint: None,
            radius: 0.0,
        },
        Primitive::PushClip(rect(64.0, 110.0, 80.0, 50.0)),
        Primitive::Quad {
            rect: rect(50.0, 100.0, 140.0, 40.0),
            color: Color::rgb(22, 105, 99),
            radius: 12.0,
        },
        Primitive::StyledText {
            rect: rect(70.0, 112.0, 200.0, 20.0),
            text: "clipped text runs off".into(),
            style,
            color: Color::WHITE,
        },
        Primitive::PopClip,
    ];
    primitives.extend(rotated_layer(photo));
    primitives.extend(ramps_and_shadows());
    Scene {
        size: Size::new(SIDE as f32, SIDE as f32),
        primitives,
    }
}

/// A turned and faded layer holding a quad and a piece of the `photo`.
fn rotated_layer(photo: Image) -> Vec<Primitive> {
    vec![
        Primitive::PushLayer {
            bounds: rect(110.0, 110.0, 70.0, 50.0),
            opacity: 0.6,
            transform: Affine::translate(-145.0, -135.0)
                .then(Affine::rotate(17.0))
                .then(Affine::translate(150.0, 150.0)),
        },
        Primitive::Quad {
            rect: rect(110.0, 110.0, 70.0, 50.0),
            color: Color::rgb(200, 80, 60),
            radius: 6.0,
        },
        Primitive::Image {
            rect: rect(118.0, 118.0, 30.0, 30.0),
            image: photo,
            source: rect(4.0, 4.0, 8.0, 8.0),
            tint: Some(Color::WHITE),
            radius: 0.0,
        },
        Primitive::PopLayer,
    ]
}

/// The gradients and shadows at the end of the scene.
fn ramps_and_shadows() -> Vec<Primitive> {
    // Light panels under the shadows: black on the dark page hardly shows
    // how far it spreads.
    let panel = |rect, radius| Primitive::Quad {
        rect,
        color: Color::rgb(226, 232, 240),
        radius,
    };
    vec![
        panel(rect(198.0, 8.0, 58.0, 76.0), 0.0),
        panel(rect(20.0, 190.0, 60.0, 40.0), 10.0),
        // A ramp and a shadow, which both renderers approximate the same
        // way and which are the easiest thing to get subtly wrong.
        Primitive::Shadow {
            rect: rect(196.0, 24.0, 40.0, 30.0),
            radius: 8.0,
            color: Color(0, 0, 0, 200),
            blur: 6.0,
            spread: 2.0,
            offset: Point { x: 3.0, y: 4.0 },
            inset: false,
        },
        Primitive::Gradient {
            rect: rect(196.0, 24.0, 40.0, 30.0),
            radius: 8.0,
            from: Point { x: 0.0, y: 0.0 },
            to: Point { x: 1.0, y: 1.0 },
            stops: vec![
                GradientStop {
                    at: 0.0,
                    color: Color::rgb(240, 200, 90),
                },
                GradientStop {
                    at: 0.45,
                    color: Color(120, 40, 200, 180),
                },
                GradientStop {
                    at: 1.0,
                    color: Color::rgb(30, 160, 210),
                },
            ],
            radial: false,
        },
        Primitive::Gradient {
            rect: rect(196.0, 150.0, 48.0, 48.0),
            radius: 24.0,
            from: Point { x: 0.5, y: 0.5 },
            to: Point { x: 1.0, y: 0.5 },
            stops: vec![
                GradientStop {
                    at: 0.0,
                    color: Color::rgb(255, 255, 255),
                },
                GradientStop {
                    at: 1.0,
                    color: Color(0, 0, 0, 0),
                },
            ],
            radial: true,
        },
        Primitive::Shadow {
            rect: rect(20.0, 190.0, 60.0, 40.0),
            radius: 10.0,
            color: Color(0, 0, 0, 160),
            blur: 5.0,
            spread: 0.0,
            offset: Point { x: 0.0, y: 0.0 },
            inset: true,
        },
    ]
}

fn gpu(scene: &Scene, size: [u32; 2], scale: f32, clear: Color) -> Vec<u8> {
    pollster::block_on(async {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .expect("graphics adapter");
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .unwrap();
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("comparison target"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let mut renderer = Renderer::with_text_system(&device, &queue, format, fonts());
        renderer
            .render(
                &device,
                &queue,
                &texture.create_view(&wgpu::TextureViewDescriptor::default()),
                size,
                scale,
                scene,
                clear,
            )
            .unwrap();
        // Rows are padded to the copy alignment in the buffer.
        let row = (size[0] * 4) as usize;
        let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("comparison readback"),
            size: (padded * size[1] as usize) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &output,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded as u32),
                    rows_per_image: Some(size[1]),
                },
            },
            texture.size(),
        );
        queue.submit(Some(encoder.finish()));
        let (sender, receiver) = std::sync::mpsc::channel();
        output
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                sender.send(result).unwrap();
            });
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        receiver.recv().unwrap().unwrap();
        let mapped = output
            .slice(..)
            .get_mapped_range()
            .expect("the readback buffer is mapped");
        let pixels = mapped
            .chunks(padded)
            .flat_map(|line| &line[..row])
            .copied()
            .collect();
        drop(mapped);
        output.unmap();
        pixels
    })
}

/// The whole scene in physical pixels, at any scale: the target is as big
/// as the scene is, so that nothing is cropped away from the comparison.
fn target(scene: &Scene, scale: f32) -> [u32; 2] {
    [
        (scene.size.width * scale).ceil() as u32,
        (scene.size.height * scale).ceil() as u32,
    ]
}

/// Renders `scene` with both renderers at `scale` and holds the pictures to
/// `agree`.
fn compare(
    name: &str,
    scene: &Scene,
    scale: f32,
    renderer: &mut CpuRenderer,
    tolerance: Tolerance,
) -> Vec<u8> {
    let clear = Color::rgb(16, 23, 34);
    let size = target(scene, scale);
    let reference = gpu(scene, size, scale, clear);
    let pixels = renderer.render(size, scale, scene, clear);
    assert_eq!(pixels.len(), reference.len());
    // COMPARE_DUMP=<directory> keeps both pictures as raw RGBA for a look.
    if let Some(directory) = std::env::var_os("COMPARE_DUMP") {
        let directory = std::path::PathBuf::from(directory);
        std::fs::write(directory.join(format!("cpu-{name}{scale}.rgba")), pixels).unwrap();
        std::fs::write(
            directory.join(format!("gpu-{name}{scale}.rgba")),
            &reference,
        )
        .unwrap();
    }
    agree(pixels, &reference, size, scale, tolerance)
}

#[test]
#[ignore = "requires a graphics adapter"]
fn the_cpu_and_the_gpu_draw_the_same_picture_within_a_stated_tolerance() {
    let scene = scene();
    for scale in [1.0, 1.25, 2.0] {
        let mut renderer = CpuRenderer::with_text_system(fonts());
        let size = target(&scene, scale);
        let first = renderer
            .render(size, scale, &scene, Color::rgb(16, 23, 34))
            .to_vec();
        // The same scene into the same reused target gives the same bytes.
        let again = renderer.render(size, scale, &scene, Color::rgb(16, 23, 34));
        assert_eq!(again, first, "not deterministic");
        compare("", &scene, scale, &mut renderer, USUAL);
    }
}

/// The side of the windows that `agree` holds to a mean of their own, and
/// how far apart their steps are.
const WINDOW: usize = 8;
const STEP: usize = 4;
/// How much the colours of the 3x3 pixels round a pixel may span, in both
/// pictures, for it to count as flat: no edge for a renderer to put out by
/// a fraction of a pixel.
const FLAT_SPAN: u8 = 12;

/// What `agree` allows on top of the statistics of the whole picture.
#[derive(Clone, Copy)]
struct Tolerance {
    /// The most that the pictures differ by on average inside a window of
    /// pixels: a shape or a glyph that is missing, or in the wrong place,
    /// fills a few.
    window: f64,
    /// The most that they differ by where both are flat, in a fill, a ramp
    /// or a shadow.
    flat: u8,
}

/// What the scenes measure within, with room for another adapter: the
/// busiest window at 20 and the flat pixels at 3.
const USUAL: Tolerance = Tolerance {
    window: 40.0,
    flat: 8,
};

/// How far apart the worst of the colour channels of two pictures are,
/// pixel by pixel.
fn differences(pixels: &[u8], reference: &[u8]) -> Vec<u8> {
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(reference.as_chunks::<4>().0)
        .map(|(a, b)| {
            (0..3)
                .map(|channel| a[channel].abs_diff(b[channel]))
                .max()
                .unwrap()
        })
        .collect()
}

/// How far apart the brightest and the darkest of the 3x3 pixels round
/// `(x, y)` are, in the channel where they are furthest.
fn span(image: &[u8], size: [usize; 2], x: usize, y: usize) -> u8 {
    (0..3)
        .map(|channel| {
            let (mut low, mut high) = (255u8, 0u8);
            for y in y.saturating_sub(1)..(y + 2).min(size[1]) {
                for x in x.saturating_sub(1)..(x + 2).min(size[0]) {
                    let value = image[(y * size[0] + x) * 4 + channel];
                    (low, high) = (low.min(value), high.max(value));
                }
            }
            high - low
        })
        .max()
        .unwrap()
}

/// Holds the two pictures to the stated tolerance, and returns how far
/// apart they are at each pixel.
#[expect(
    clippy::print_stdout,
    reason = "the numbers are read by hand when the comparison drifts"
)]
fn agree(
    pixels: &[u8],
    reference: &[u8],
    size: [u32; 2],
    scale: f32,
    tolerance: Tolerance,
) -> Vec<u8> {
    let size = size.map(|side| side as usize);
    let count = (size[0] * size[1]) as f64;
    let differences = differences(pixels, reference);
    let mean = differences.iter().map(|d| f64::from(*d)).sum::<f64>() / count;
    let share = |over: u8| differences.iter().filter(|d| **d > over).count() as f64 / count;
    // The mean difference inside each window that fits the picture.
    let mut busiest = 0.0f64;
    for top in (0..size[1].saturating_sub(WINDOW - 1)).step_by(STEP) {
        for left in (0..size[0].saturating_sub(WINDOW - 1)).step_by(STEP) {
            let sum: usize = (top..top + WINDOW)
                .flat_map(|y| &differences[y * size[0] + left..][..WINDOW])
                .map(|d| usize::from(*d))
                .sum();
            busiest = busiest.max(sum as f64 / (WINDOW * WINDOW) as f64);
        }
    }
    // Where both pictures are flat, however much they differ.
    let mut flattest = 0u8;
    for y in 0..size[1] {
        for x in 0..size[0] {
            if span(pixels, size, x, y).max(span(reference, size, x, y)) <= FLAT_SPAN {
                flattest = flattest.max(differences[y * size[0] + x]);
            }
        }
    }
    println!(
        "scale {scale}: mean {mean:.3}, over 8: {:.2}%, over 32: {:.2}%, over 96: {:.3}%, \
         max {}, busiest window {busiest:.1}, flat {flattest}",
        share(8) * 100.0,
        share(32) * 100.0,
        share(96) * 100.0,
        differences.iter().max().unwrap()
    );
    // What differs is edges: a line of pixels around shapes and glyphs.
    // Flat areas agree, large errors are rare, and nothing is misplaced,
    // which would show as whole regions far apart. Measured on this
    // machine: a mean of 0.16 to 0.60, at most 0.69% of pixels over 32.
    // The bounds leave room for another adapter's filtering.
    assert!(mean < 1.2, "mean difference {mean}");
    assert!(
        share(8) < 0.04,
        "{:.2}% of pixels differ by more than 8",
        share(8) * 100.0
    );
    assert!(
        share(32) < 0.015,
        "{:.2}% of pixels differ by more than 32",
        share(32) * 100.0
    );
    assert!(
        share(96) < 0.004,
        "{:.3}% of pixels differ by more than 96",
        share(96) * 100.0
    );
    // The same, window by window, where a defect in one shape or one glyph
    // is a sliver of the whole picture.
    assert!(
        busiest < tolerance.window,
        "pictures differ by {busiest:.1} on average in one {WINDOW}-pixel window"
    );
    // And a smooth area is the same to a few levels.
    assert!(
        flattest <= tolerance.flat,
        "flat areas differ by {flattest}, at most {} allowed",
        tolerance.flat
    );
    differences
}

/// Fills with curves, a hole and sharp corners; strokes open and closed,
/// mitred and bevelled, translucent and thinner than a pixel.
fn paths() -> Scene {
    let at = |x: f32, y: f32| Point { x, y };
    let mut star = Path::new();
    for index in 0..10 {
        let angle = std::f32::consts::PI * index as f32 / 5.0;
        let reach = if index % 2 == 0 { 50.0 } else { 20.0 };
        let point = at(64.0 + reach * angle.sin(), 64.0 - reach * angle.cos());
        if index == 0 {
            star.move_to(point);
        } else {
            star.line_to(point);
        }
    }
    star.close();
    let mut ring = Path::new();
    ring.move_to(at(140.0, 64.0))
        .cubic_to(at(140.0, 30.0), at(240.0, 30.0), at(240.0, 64.0))
        .cubic_to(at(240.0, 98.0), at(140.0, 98.0), at(140.0, 64.0))
        .close()
        .move_to(at(170.0, 64.0))
        .quad_to(at(190.0, 84.0), at(210.0, 64.0))
        .quad_to(at(190.0, 44.0), at(170.0, 64.0))
        .close();
    let mut wave = Path::new();
    wave.move_to(at(20.0, 160.0))
        .cubic_to(at(60.0, 110.0), at(100.0, 210.0), at(140.0, 160.0))
        .quad_to(at(180.0, 120.0), at(236.0, 150.0));
    let mut zigzag = Path::new();
    zigzag
        .move_to(at(20.0, 240.0))
        .line_to(at(60.0, 200.0))
        .line_to(at(70.0, 240.0))
        .line_to(at(80.0, 200.0))
        .close();
    let mut hair = Path::new();
    hair.move_to(at(100.0, 205.0)).line_to(at(236.0, 245.0));
    Scene {
        size: Size::new(SIDE as f32, SIDE as f32),
        primitives: vec![
            Primitive::Path {
                path: star,
                fill: Some(Color::rgb(250, 204, 21).into()),
                stroke: Some(Stroke {
                    width: 3.0,
                    color: Color::rgb(180, 83, 9),
                    ..Stroke::default()
                }),
            },
            Primitive::Path {
                path: ring,
                fill: Some(Color(56, 189, 248, 200).into()),
                stroke: None,
            },
            Primitive::Path {
                path: wave,
                fill: None,
                stroke: Some(Stroke {
                    width: 6.0,
                    color: Color(244, 114, 182, 180),
                    ..Stroke::default()
                }),
            },
            Primitive::Path {
                path: zigzag,
                fill: None,
                stroke: Some(Stroke {
                    width: 4.0,
                    color: Color::rgb(255, 255, 255),
                    ..Stroke::default()
                }),
            },
            Primitive::Path {
                path: hair,
                fill: None,
                stroke: Some(Stroke {
                    width: 0.5,
                    color: Color::rgb(255, 255, 255),
                    ..Stroke::default()
                }),
            },
        ],
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn paths_look_the_same_on_both_renderers() {
    let scene = paths();
    for scale in [1.0, 1.25, 2.0] {
        compare("paths-", &scene, scale, &mut CpuRenderer::new(), USUAL);
    }
}

/// Joins and caps of every kind, a dashed curve and a dotted ring, an
/// even-odd fill and linear and radial gradient fills.
fn path_styles() -> Scene {
    let mut primitives = stroked_paths();
    primitives.extend(filled_paths());
    Scene {
        size: Size::new(SIDE as f32, SIDE as f32),
        primitives,
    }
}

/// Joins and caps of every kind, a dashed curve and a dotted ring.
fn stroked_paths() -> Vec<Primitive> {
    let at = |x: f32, y: f32| Point { x, y };
    let corner = |x: f32, y: f32| {
        let mut path = Path::new();
        path.move_to(at(x, y + 40.0))
            .line_to(at(x + 16.0, y))
            .line_to(at(x + 36.0, y + 40.0));
        path
    };
    let mut primitives = Vec::new();
    for (index, (join, cap)) in [
        (Join::Miter, Cap::Butt),
        (Join::Round, Cap::Round),
        (Join::Bevel, Cap::Square),
    ]
    .into_iter()
    .enumerate()
    {
        primitives.push(Primitive::Path {
            path: corner(14.0 + 56.0 * index as f32, 12.0),
            fill: None,
            stroke: Some(Stroke {
                width: 10.0,
                color: Color::rgb(250, 204, 21),
                join,
                cap,
                ..Stroke::default()
            }),
        });
    }
    let mut wave = Path::new();
    wave.move_to(at(14.0, 100.0))
        .cubic_to(at(60.0, 60.0), at(100.0, 140.0), at(150.0, 100.0))
        .quad_to(at(180.0, 80.0), at(240.0, 110.0));
    primitives.push(Primitive::Path {
        path: wave,
        fill: None,
        stroke: Some(Stroke {
            width: 5.0,
            color: Color::rgb(244, 114, 182),
            cap: Cap::Round,
            dash: Some(Dash {
                lengths: vec![12.0, 8.0],
                offset: 3.0,
            }),
            ..Stroke::default()
        }),
    });
    let mut dotted = Path::new();
    dotted
        .move_to(at(60.0, 130.0))
        .line_to(at(108.0, 130.0))
        .line_to(at(108.0, 178.0))
        .line_to(at(60.0, 178.0))
        .close();
    primitives.push(Primitive::Path {
        path: dotted,
        fill: None,
        stroke: Some(Stroke {
            width: 6.0,
            color: Color::rgb(255, 255, 255),
            join: Join::Round,
            cap: Cap::Round,
            dash: Some(Dash::new([0.0, 12.0])),
            ..Stroke::default()
        }),
    });
    primitives
}

/// An even-odd fill and linear and radial gradient fills.
fn filled_paths() -> Vec<Primitive> {
    let at = |x: f32, y: f32| Point { x, y };
    let mut primitives = Vec::new();
    let mut star = Path::new();
    for index in 0..5 {
        let angle = std::f32::consts::PI * 4.0 * index as f32 / 5.0;
        let point = at(190.0 + 40.0 * angle.sin(), 160.0 - 40.0 * angle.cos());
        if index == 0 {
            star.move_to(point);
        } else {
            star.line_to(point);
        }
    }
    star.close();
    primitives.push(Primitive::Path {
        path: star,
        fill: Some(Fill {
            rule: FillRule::EvenOdd,
            ..Color::rgb(56, 189, 248).into()
        }),
        stroke: None,
    });
    let stops = vec![
        GradientStop {
            at: 0.0,
            color: Color::rgb(239, 68, 68),
        },
        GradientStop {
            at: 0.5,
            color: Color::rgb(250, 204, 21),
        },
        GradientStop {
            at: 1.0,
            color: Color::rgb(37, 99, 235),
        },
    ];
    let mut leaf = Path::new();
    leaf.move_to(at(14.0, 240.0))
        .cubic_to(at(14.0, 190.0), at(70.0, 190.0), at(120.0, 190.0))
        .cubic_to(at(120.0, 240.0), at(70.0, 250.0), at(14.0, 240.0))
        .close();
    primitives.push(Primitive::Path {
        path: leaf,
        fill: Some(Fill {
            brush: Brush::Linear {
                from: at(0.0, 0.0),
                to: at(1.0, 1.0),
                stops: stops.clone(),
            },
            rule: FillRule::NonZero,
        }),
        stroke: Some(Stroke {
            width: 2.0,
            color: Color::rgb(255, 255, 255),
            ..Stroke::default()
        }),
    });
    let mut disc = Path::new();
    disc.move_to(at(160.0, 215.0))
        .cubic_to(at(160.0, 190.0), at(240.0, 190.0), at(240.0, 215.0))
        .cubic_to(at(240.0, 245.0), at(160.0, 245.0), at(160.0, 215.0))
        .close();
    primitives.push(Primitive::Path {
        path: disc,
        fill: Some(Fill {
            brush: Brush::Radial {
                from: at(0.5, 0.5),
                to: at(1.0, 0.5),
                stops,
            },
            rule: FillRule::NonZero,
        }),
        stroke: None,
    });
    primitives
}

#[test]
#[ignore = "requires a graphics adapter"]
fn path_styles_look_the_same_on_both_renderers() {
    let scene = path_styles();
    for scale in [1.0, 1.25, 2.0] {
        compare(
            "path-styles-",
            &scene,
            scale,
            &mut CpuRenderer::new(),
            USUAL,
        );
    }
}

/// The scene of strokes that are nearly nothing is looser: dashes of 0.4 and
/// 0.6 are finer than a pixel, so the CPU draws a band of the coverage they
/// add up to and the GPU one a little darker (25 levels at scale 1, none at
/// the others), and the busiest window measures 36.
const FINE: Tolerance = Tolerance {
    window: 60.0,
    flat: 32,
};

/// Where a stroke is nearly nothing: dashes of no length and under a pixel,
/// strokes that go nowhere, a line closed on itself, and a pattern too fine
/// to cut.
fn path_edges() -> Scene {
    let at = |x: f32, y: f32| Point { x, y };
    let line = |y: f32| {
        let mut path = Path::new();
        path.move_to(at(16.0, y)).line_to(at(240.0, y));
        path
    };
    let white = Color::rgb(255, 255, 255);
    let styled = |path: Path, width: f32, cap, dash: Option<Dash>| Primitive::Path {
        path,
        fill: None,
        stroke: Some(Stroke {
            width,
            color: white,
            cap,
            dash,
            ..Stroke::default()
        }),
    };
    let mut primitives = vec![
        styled(line(20.0), 6.0, Cap::Butt, Some(Dash::new([0.0, 14.0]))),
        styled(line(40.0), 6.0, Cap::Round, Some(Dash::new([0.0, 14.0]))),
        styled(line(60.0), 6.0, Cap::Square, Some(Dash::new([0.0, 14.0]))),
        styled(line(80.0), 4.0, Cap::Butt, Some(Dash::new([0.4, 0.6]))),
        styled(line(100.0), 4.0, Cap::Butt, Some(Dash::new([1.5, 1.5]))),
        styled(
            line(120.0),
            4.0,
            Cap::Butt,
            Some(Dash {
                lengths: vec![9.0, 5.0],
                offset: -23.0,
            }),
        ),
        styled(line(140.0), 4.0, Cap::Butt, Some(Dash::new([0.01, 0.01]))),
    ];
    for (index, cap) in [Cap::Butt, Cap::Round, Cap::Square].into_iter().enumerate() {
        let x = 30.0 + 40.0 * index as f32;
        let mut point = Path::new();
        point.move_to(at(x, 170.0)).line_to(at(x, 170.0));
        primitives.push(styled(point, 12.0, cap, None));
        let mut closed = Path::new();
        closed.move_to(at(x, 200.0)).close();
        primitives.push(styled(closed, 12.0, cap, None));
    }
    for (index, join) in [Join::Miter, Join::Round, Join::Bevel]
        .into_iter()
        .enumerate()
    {
        let x = 150.0 + 30.0 * index as f32;
        let mut closed = Path::new();
        closed.move_to(at(x, 160.0)).line_to(at(x, 200.0)).close();
        primitives.push(Primitive::Path {
            path: closed,
            fill: None,
            stroke: Some(Stroke {
                width: 10.0,
                color: white,
                join,
                cap: Cap::Square,
                ..Stroke::default()
            }),
        });
    }
    Scene {
        size: Size::new(SIDE as f32, SIDE as f32),
        primitives,
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn path_edges_look_the_same_on_both_renderers() {
    let scene = path_edges();
    for scale in [1.0, 1.25, 2.0] {
        compare("path-edges-", &scene, scale, &mut CpuRenderer::new(), FINE);
    }
}

/// Strokes of curves: tips where one turns back on itself, ends and dots that
/// lie at an angle, a corner between two, and a loop left open.
fn curve_strokes() -> Scene {
    let at = |x: f32, y: f32| Point { x, y };
    let curve = |from: Point, points: &[Point]| {
        let mut path = Path::new();
        path.move_to(from);
        match *points {
            [control, to] => path.quad_to(control, to),
            [first, second, to] => path.cubic_to(first, second, to),
            _ => unreachable!(),
        };
        path
    };
    let cusp = curve(
        at(10.0, 10.0),
        &[at(90.0, 90.0), at(10.0, 90.0), at(90.0, 10.0)],
    );
    let hairpin = curve(at(118.0, 10.0), &[at(120.0, 130.0), at(122.0, 10.0)]);
    let back = curve(at(160.0, 10.0), &[at(160.0, 130.0), at(160.0, 10.0)]);
    let arch = curve(at(20.0, 160.0), &[at(20.0, 110.0), at(110.0, 120.0)]);
    let dots = curve(at(130.0, 170.0), &[at(130.0, 100.0), at(240.0, 100.0)]);
    let mut corner = Path::new();
    corner
        .move_to(at(20.0, 240.0))
        .quad_to(at(20.0, 190.0), at(70.0, 190.0))
        .quad_to(at(70.0, 230.0), at(110.0, 240.0));
    let knot = curve(
        at(180.0, 240.0),
        &[at(100.0, 160.0), at(260.0, 160.0), at(180.0, 240.0)],
    );
    let styled = |path: Path, width: f32, cap, dash: Option<Dash>| Primitive::Path {
        path,
        fill: None,
        stroke: Some(Stroke {
            width,
            color: Color::rgb(255, 255, 255),
            cap,
            dash,
            ..Stroke::default()
        }),
    };
    Scene {
        size: Size::new(SIDE as f32, SIDE as f32),
        primitives: vec![
            styled(cusp, 16.0, Cap::Butt, None),
            styled(hairpin, 20.0, Cap::Butt, None),
            styled(back, 20.0, Cap::Butt, None),
            styled(arch, 24.0, Cap::Square, None),
            styled(dots, 12.0, Cap::Square, Some(Dash::new([0.0, 24.0]))),
            styled(corner, 16.0, Cap::Butt, None),
            styled(knot, 12.0, Cap::Butt, None),
        ],
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn curve_strokes_look_the_same_on_both_renderers() {
    let scene = curve_strokes();
    for scale in [1.0, 1.25, 2.0] {
        compare("curves-", &scene, scale, &mut CpuRenderer::new(), USUAL);
    }
}

/// A large image with detail one pixel wide and a translucent half, drawn
/// well below its size, squashed and cropped.
fn shrunken() -> Scene {
    let mut rgba = Vec::new();
    for y in 0..512u32 {
        for x in 0..512u32 {
            let alpha = if x + y < 512 { 255 } else { 120 };
            let blue = if (x + y) % 2 == 0 { 255 } else { 0 };
            rgba.extend([(x / 2) as u8, (y / 2) as u8, blue, alpha]);
        }
    }
    let photo = Image::from_rgba8(512, 512, rgba).unwrap();
    let draw = |rect: Rect, source: Rect| Primitive::Image {
        rect,
        image: photo.clone(),
        source,
        tint: None,
        radius: 0.0,
    };
    let whole = rect(0.0, 0.0, 512.0, 512.0);
    Scene {
        size: Size::new(160.0, 160.0),
        primitives: vec![
            draw(rect(4.0, 4.0, 88.0, 88.0), whole),
            draw(rect(100.0, 4.0, 40.0, 40.0), whole),
            draw(rect(4.0, 100.0, 140.0, 20.0), whole),
            draw(
                rect(100.0, 52.0, 48.0, 48.0),
                rect(128.0, 128.0, 256.0, 256.0),
            ),
        ],
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn shrunken_images_look_the_same_on_both_renderers() {
    let scene = shrunken();
    for scale in [1.0, 1.25] {
        let differences = compare("shrunken-", &scene, scale, &mut CpuRenderer::new(), USUAL);
        // Smooth content, so a filter weight or a colour space that is wrong
        // shows everywhere (measured: 2).
        let worst = differences.iter().max().unwrap();
        assert!(*worst <= 8, "shrunken images differ by {worst}");
    }
}

/// A 4x4 checker of four colours, one of them translucent, drawn without
/// smoothing: enlarged, cropped, mirrored and shrunk. No pixel centre falls
/// on an edge of a texel or of a rectangle at any of the scales below, where
/// either texel would be right.
fn pixelated() -> Scene {
    let colours = [
        [230, 40, 40, 255],
        [40, 200, 60, 255],
        [40, 80, 230, 255],
        [250, 250, 250, 128],
    ];
    let rgba: Vec<u8> = (0..16)
        .flat_map(|texel| colours[(texel + texel / 4) % 4])
        .collect();
    let image = Image::from_rgba8(4, 4, rgba).unwrap().smooth(false);
    let draw = |rect: Rect, source: Rect| Primitive::Image {
        rect,
        image: image.clone(),
        source,
        tint: None,
        radius: 0.0,
    };
    let whole = rect(0.0, 0.0, 4.0, 4.0);
    Scene {
        size: Size::new(250.0, 250.0),
        primitives: vec![
            draw(rect(4.3, 4.3, 119.7, 119.7), whole),
            draw(rect(130.3, 4.3, 99.1, 77.3), whole),
            draw(rect(4.3, 130.2, 80.7, 80.7), rect(1.0, 1.0, 2.0, 2.0)),
            draw(rect(90.2, 130.3, 61.7, 61.7), rect(4.0, 0.0, -4.0, 4.0)),
            draw(rect(160.15, 130.15, 3.3, 3.3), whole),
        ],
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn pixelated_images_look_the_same_on_both_renderers() {
    let scene = pixelated();
    for scale in [1.0, 1.25, 2.0] {
        let differences = compare("pixelated-", &scene, scale, &mut CpuRenderer::new(), USUAL);
        // Hard edges, so smoothing one side shows as a difference at each
        // (measured: none).
        let worst = differences.iter().max().unwrap();
        assert!(*worst <= 8, "pixelated images differ by {worst}");
    }
}

/// A card with a header that is round on top and a body that is square, at
/// whole and fractional positions, every corner of its own, a radius too big
/// for its box, a translucent one, and the ramp and the border the kernel
/// draws for corners that differ.
fn corner_radii() -> Scene {
    let at = |x: f32, y: f32| Point { x, y };
    let page = Color::rgb(30, 41, 59);
    let card = Color::rgb(51, 65, 85);
    let header = Color::rgb(14, 116, 144);
    let quad = |rect, color, corners| Primitive::RoundedQuad {
        rect,
        color,
        corners,
    };
    let ramp = |rect: Rect, corners| Primitive::Path {
        path: Path::rounded_rect_corners(rect, corners),
        fill: Some(Fill {
            brush: Brush::Linear {
                from: at(0.0, 0.0),
                to: at(1.0, 1.0),
                stops: vec![
                    GradientStop {
                        at: 0.0,
                        color: Color::rgb(250, 204, 21),
                    },
                    GradientStop {
                        at: 1.0,
                        color: Color::rgb(220, 38, 38),
                    },
                ],
            },
            rule: FillRule::NonZero,
        }),
        stroke: None,
    };
    let primitives = vec![
        // The issue's card: a rounded card, a header on top of it and a body.
        Primitive::Quad {
            rect: rect(16.0, 16.0, 104.0, 100.0),
            color: card,
            radius: 12.0,
        },
        quad(rect(16.0, 16.0, 104.0, 32.0), header, Corners::top(12.0)),
        Primitive::Path {
            path: Path::rounded_rect_corners(rect(16.5, 16.5, 103.0, 99.0), Corners::all(11.5)),
            fill: None,
            stroke: Some(Stroke {
                width: 1.0,
                color: Color::rgb(148, 163, 184),
                ..Stroke::default()
            }),
        },
        // The footer, round at the bottom.
        quad(
            rect(136.0, 16.0, 104.0, 32.0),
            header,
            Corners::bottom(12.0),
        ),
        // Each corner of its own, at fractional positions.
        quad(
            rect(136.5, 60.25, 50.5, 40.5),
            Color::rgb(34, 197, 94),
            Corners::new(16.0, 4.0, 12.0, 0.0),
        ),
        quad(
            rect(196.25, 60.75, 44.0, 40.0),
            Color(244, 63, 94, 160),
            Corners::new(0.0, 14.0, 0.0, 14.0),
        ),
        // Radii that do not fit the box: scaled together.
        quad(
            rect(16.0, 132.0, 60.0, 30.0),
            Color::rgb(168, 85, 247),
            Corners::new(40.0, 40.0, 10.0, 0.0),
        ),
        // One corner far past the box.
        quad(
            rect(88.0, 132.0, 40.0, 40.0),
            Color::rgb(56, 189, 248),
            Corners::new(500.0, 0.0, 0.0, 0.0),
        ),
        // The ramp and the border of a header with its own corners.
        ramp(rect(140.0, 132.0, 100.0, 40.0), Corners::top(14.0)),
        Primitive::Path {
            path: Path::rounded_rect_corners(rect(140.5, 188.5, 99.0, 39.0), Corners::top(13.5)),
            fill: None,
            stroke: Some(Stroke {
                width: 1.0,
                color: Color::rgb(226, 232, 240),
                ..Stroke::default()
            }),
        },
        // Four equal corners, which the kernel would send as a quad.
        quad(rect(16.0, 188.0, 80.0, 40.0), card, Corners::all(10.0)),
    ];
    let mut scene = Scene {
        size: Size::new(SIDE as f32, SIDE as f32),
        primitives,
    };
    scene.primitives.insert(
        0,
        Primitive::Quad {
            rect: rect(0.0, 0.0, SIDE as f32, SIDE as f32),
            color: page,
            radius: 0.0,
        },
    );
    scene
}

#[test]
#[ignore = "requires a graphics adapter"]
fn corner_radii_look_the_same_on_both_renderers() {
    let scene = corner_radii();
    for scale in [1.0, 1.25, 2.0] {
        compare(
            "corner-radii-",
            &scene,
            scale,
            &mut CpuRenderer::new(),
            USUAL,
        );
    }
}
