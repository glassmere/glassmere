use glassmere_render_wgpu::{CustomDraw, RenderFrame, Renderer, TextSystem, wgpu};
use glassmere_scene::{
    Affine, Brush, Cap, Color, Corners, Dash, Fill, FillRule, FontFamily, GradientStop, Image,
    Path, Point, Primitive, Rect, Scene, Size, Stroke, TextMeasurer, TextSpan, TextStyle, TextWrap,
    VectorImage,
};

/// GPU tests take turns. The test harness starts one thread per core, and many
/// devices created at the same moment in one process stall some drivers: with
/// eighteen tests on a 24-core machine the Direct3D 12 runs hung about half the
/// time, and never with four threads. An app creates one device.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn turn() -> std::sync::MutexGuard<'static, ()> {
    // A failed test must not take the others down with a poisoned lock.
    TURN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Requires a hardware or software graphics adapter. Run explicitly on a machine
/// with graphics drivers: cargo test -p glassmere-render-wgpu --test gpu -- --ignored
#[test]
#[ignore = "requires a graphics adapter"]
fn renders_ordered_clipped_quads_and_shaped_text_at_two_x_scale() {
    let _turn = turn();
    pollster::block_on(async {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .expect("graphics adapter");
        eprintln!("GPU smoke adapter: {:?}", adapter.get_info());
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                memory_hints: wgpu::MemoryHints::Manual {
                    suballocated_device_memory_block_size: 4 * 1024 * 1024..16 * 1024 * 1024,
                },
                required_limits: wgpu::Limits {
                    max_non_sampler_bindings: 4096,
                    ..Default::default()
                },
                ..Default::default()
            })
            .await
            .unwrap();
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("smoke target"),
            size: wgpu::Extent3d {
                width: 128,
                height: 128,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let mut renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        let scene = smoke_scene();
        render_and_reuse(&device, &queue, &texture, &mut renderer, &scene);
        let data = readback(&device, &queue, &texture, 128, 128);
        let pixel = |x: usize, y: usize| &data[(y * 128 + x) * 4..(y * 128 + x) * 4 + 4];
        assert_eq!(pixel(2, 2), [200, 0, 0, 255]);
        assert_eq!(pixel(16, 16), [0, 180, 0, 255]);
        assert_eq!(pixel(44, 16), [200, 0, 0, 255]);
        for y in 2..46 {
            for x in 66..126 {
                assert_eq!(pixel(x, y), [0, 0, 220, 255]);
            }
        }
        for y in 64..128 {
            for x in 32..128 {
                assert_eq!(&pixel(x, y)[1..3], [0, 0], "text escaped its clip");
            }
        }
        let ink = (66..126)
            .flat_map(|y| (2..126).map(move |x| (x, y)))
            .filter(|(x, y)| pixel(*x, *y)[1] > 100)
            .count();
        assert!(
            ink > 100,
            "Expected visible shaped glyphs, found {ink} ink pixels"
        );
        wrapped_text_stays_in_bounds(&device, &queue, &texture, &mut renderer);
    });
}

/// Ordered quads, text clipped to a column, and a quad over more text.
fn smoke_scene() -> Scene {
    Scene {
        size: Size::new(64.0, 64.0),
        primitives: vec![
            Primitive::Quad {
                rect: rect(0.0, 0.0, 64.0, 64.0),
                color: Color::rgb(200, 0, 0),
                radius: 0.0,
            },
            Primitive::PushClip(rect(4.0, 4.0, 16.0, 16.0)),
            Primitive::Quad {
                rect: rect(0.0, 0.0, 64.0, 64.0),
                color: Color::rgb(0, 180, 0),
                radius: 0.0,
            },
            Primitive::PopClip,
            Primitive::PushClip(rect(0.0, 32.0, 16.0, 32.0)),
            Primitive::Text {
                rect: rect(0.0, 32.0, 64.0, 32.0),
                text: "Hello".into(),
                font_size: 16.0,
                color: Color::WHITE,
            },
            Primitive::PopClip,
            Primitive::Text {
                rect: rect(32.0, 0.0, 32.0, 24.0),
                text: "X".into(),
                font_size: 16.0,
                color: Color::WHITE,
            },
            // This quad must cover the previous X: renderers cannot batch all text last.
            Primitive::Quad {
                rect: rect(32.0, 0.0, 32.0, 24.0),
                color: Color::rgb(0, 0, 220),
                radius: 0.0,
            },
        ],
    }
}

/// Renders `scene` once and then from the cache, and checks what the frames
/// prepare again.
fn render_and_reuse(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    renderer: &mut Renderer,
    scene: &Scene,
) {
    renderer
        .render(
            device,
            queue,
            &texture.create_view(&wgpu::TextureViewDescriptor::default()),
            [128, 128],
            2.0,
            scene,
            Color::rgb(0, 0, 0),
        )
        .unwrap();
    for _ in 0..4 {
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut frame = RenderFrame::new(
            device,
            queue,
            &view,
            [128, 128],
            2.0,
            scene,
            Color::rgb(0, 0, 0),
        );
        frame.scene_changed = false;
        renderer.render_cached(frame).unwrap();
    }
    assert_eq!(
        renderer.stats().preparations,
        1,
        "exposure frames reuse prepared geometry and glyphs"
    );
    assert_eq!(renderer.stats().quad_buffer_allocations, 1);
    assert_eq!(renderer.stats().text_batches, 1);
    assert_eq!(renderer.stats().text_renderer_allocations, 1);
    // A changed scene and a DPI change each invalidate prepared data, while
    // updates that fit the existing quad buffer do not allocate another one.
    for (scale, changed) in [(2.0, true), (1.0, false), (2.0, false)] {
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut frame = RenderFrame::new(
            device,
            queue,
            &view,
            [128, 128],
            scale,
            scene,
            Color::rgb(0, 0, 0),
        );
        frame.scene_changed = changed;
        renderer.render_cached(frame).unwrap();
    }
    assert_eq!(renderer.stats().preparations, 4);
    assert_eq!(renderer.stats().quad_buffer_allocations, 1);
}

/// Wrapped lines share the measured line height, and the text stays inside its
/// bounds.
fn wrapped_text_stays_in_bounds(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    renderer: &mut Renderer,
) {
    let style = TextStyle {
        font_size: 10.0,
        family: FontFamily::Monospace,
        weight: 700,
        wrap: TextWrap::Word,
        ..TextStyle::default()
    };
    let text = "AA AA AA AA";
    let size = renderer
        .text_system()
        .measure_styled(text, &style, Some(26.0));
    assert!(
        size.height >= 56.0,
        "four wrapped lines should share the measured line height"
    );
    let wrapped = Scene {
        size: Size::new(64.0, 64.0),
        primitives: vec![
            Primitive::PushClip(rect(8.0, 2.0, 26.0, 62.0)),
            Primitive::StyledText {
                rect: rect(8.0, 2.0, 26.0, 62.0),
                text: text.into(),
                style,
                color: Color::WHITE,
            },
            Primitive::PopClip,
        ],
    };
    renderer
        .render(
            device,
            queue,
            &texture.create_view(&wgpu::TextureViewDescriptor::default()),
            [128, 128],
            2.0,
            &wrapped,
            Color::rgb(0, 0, 0),
        )
        .unwrap();
    let data = readback(device, queue, texture, 128, 128);
    let pixel = |x: usize, y: usize| &data[(y * 128 + x) * 4..(y * 128 + x) * 4 + 4];
    for line in 0..4 {
        let ink = (4 + line * 28..32 + line * 28)
            .flat_map(|y| (16..68).map(move |x| (x, y)))
            .filter(|(x, y)| pixel(*x, *y)[0] > 100)
            .count();
        assert!(ink > 40, "missing wrapped line {line}: {ink} pixels");
    }
    for y in 0..128 {
        for x in 0..128 {
            if !(16..68).contains(&x) || y < 4 {
                assert_eq!(
                    pixel(x, y),
                    [0, 0, 0, 255],
                    "wrapped text escaped its bounds"
                );
            }
        }
    }
}

fn readback(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: usize,
    height: usize,
) -> Vec<u8> {
    let padded = (width * 4).div_ceil(256) * 256;
    let output = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("snapshot readback"),
        size: (padded * height) as u64,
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
                rows_per_image: Some(height as u32),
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
    let data = output
        .slice(..)
        .get_mapped_range()
        .expect("the readback buffer is mapped");
    let pixels = data
        .chunks(padded)
        .flat_map(|row| row[..width * 4].iter().copied())
        .collect();
    drop(data);
    output.unmap();
    pixels
}

/// Uses only the bundled font, so the reference is stable across machines.
/// Regenerate with `UPDATE_SNAPSHOTS=1` after intentional rendering changes.
#[test]
#[ignore = "requires a graphics adapter"]
fn pixel_snapshot_matches_reference_with_bundled_font() {
    const WIDTH: usize = 96;
    const HEIGHT: usize = 64;
    let _turn = turn();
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
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("snapshot target"),
            size: wgpu::Extent3d {
                width: WIDTH as u32,
                height: HEIGHT as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let fonts =
            TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()]);
        let mut renderer =
            Renderer::with_text_system(&device, &queue, wgpu::TextureFormat::Rgba8UnormSrgb, fonts);
        let rect = |x, y, width, height| Rect {
            x,
            y,
            width,
            height,
        };
        let scene = Scene {
            size: Size::new(WIDTH as f32, HEIGHT as f32),
            primitives: vec![
                Primitive::Quad {
                    rect: rect(4.0, 4.0, 40.0, 24.0),
                    color: Color::rgb(22, 105, 99),
                    radius: 6.0,
                },
                Primitive::Quad {
                    rect: rect(52.0, 8.0, 36.0, 48.0),
                    color: Color::rgb(64, 48, 96),
                    radius: 10.0,
                },
                Primitive::PushClip(rect(0.0, 30.0, 48.0, 20.0)),
                Primitive::Text {
                    rect: rect(4.0, 28.0, 60.0, 30.0),
                    text: "Ag 1".into(),
                    font_size: 16.0,
                    color: Color::WHITE,
                },
                Primitive::PopClip,
            ],
        };
        renderer
            .render(
                &device,
                &queue,
                &texture.create_view(&wgpu::TextureViewDescriptor::default()),
                [WIDTH as u32, HEIGHT as u32],
                1.0,
                &scene,
                Color::rgb(15, 23, 34),
            )
            .unwrap();
        let actual = readback(&device, &queue, &texture, WIDTH, HEIGHT);
        let ink = actual
            .chunks(4)
            .filter(|p| p[0] > 128 && p[1] > 128)
            .count();
        assert!(
            ink > 20,
            "expected shaped glyphs from the bundled font, got {ink} ink pixels"
        );

        assert_matches_reference(&actual, WIDTH, HEIGHT);
    });
}

/// Compares `actual`, `width` by `height` pixels, with the reference picture:
/// no channel may be more than 4 levels off, which the adapters tried (an
/// NVIDIA GPU and Mesa's lavapipe) are within 1 of; a missing or moved glyph
/// is far more. Writes the reference when `UPDATE_SNAPSHOTS` is set or there
/// is none.
fn assert_matches_reference(actual: &[u8], width: usize, height: usize) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let reference = dir.join("reference.rgba");
    let write = || {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&reference, actual).unwrap();
        let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
        ppm.extend(actual.chunks(4).flat_map(|p| p[..3].iter().copied()));
        std::fs::write(dir.join("reference.ppm"), ppm).unwrap();
    };
    let updating = std::env::var_os("UPDATE_SNAPSHOTS").is_some_and(|value| {
        !(value.is_empty() || value == "0" || value.eq_ignore_ascii_case("false"))
    });
    if updating {
        write();
        return;
    }
    let Ok(expected) = std::fs::read(&reference) else {
        write();
        panic!(
            "pixel snapshot created at {}; review reference.ppm and rerun",
            reference.display()
        );
    };
    assert_eq!(expected.len(), actual.len(), "reference size changed");
    let worst = expected
        .iter()
        .zip(actual)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0);
    assert!(
        worst <= 4,
        "a channel is {worst} levels off the reference; set UPDATE_SNAPSHOTS=1 if the change is intended"
    );
}

/// A 128×128 sRGB target and a bundled-font renderer for the layer tests.
struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    texture: wgpu::Texture,
    renderer: Renderer,
    /// Released last, after the device is gone.
    _turn: std::sync::MutexGuard<'static, ()>,
}

const SIDE: usize = 128;
const RED: Color = Color(255, 0, 0, 255);
const BLUE: Color = Color(0, 0, 255, 255);

impl Gpu {
    fn new() -> Self {
        Self::with_features(wgpu::Features::empty())
    }

    /// Requests those of `wanted` the adapter has, as a host would.
    fn with_features(wanted: wgpu::Features) -> Self {
        Self::request(wanted, wgpu::Limits::default())
    }

    /// A device that holds no buffer over `max_buffer_size` bytes.
    fn with_buffer_limit(max_buffer_size: u64) -> Self {
        let limits = wgpu::Limits {
            max_buffer_size,
            ..wgpu::Limits::default()
        };
        Self::request(wgpu::Features::empty(), limits)
    }

    fn request(wanted: wgpu::Features, limits: wgpu::Limits) -> Self {
        let turn = turn();
        pollster::block_on(async {
            let instance = wgpu::Instance::new(
                wgpu::InstanceDescriptor::new_without_display_handle_from_env(),
            );
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions::default())
                .await
                .expect("graphics adapter");
            let (device, queue) = adapter
                .request_device(&wgpu::DeviceDescriptor {
                    required_features: adapter.features() & wanted,
                    required_limits: limits,
                    ..Default::default()
                })
                .await
                .unwrap();
            let format = wgpu::TextureFormat::Rgba8UnormSrgb;
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("layer target"),
                size: wgpu::Extent3d {
                    width: SIDE as u32,
                    height: SIDE as u32,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let fonts =
                TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()]);
            let renderer = Renderer::with_text_system(&device, &queue, format, fonts);
            Self {
                device,
                queue,
                texture,
                renderer,
                _turn: turn,
            }
        })
    }

    fn render(&mut self, scale: f32, primitives: &[Primitive], changed: bool) -> Vec<u8> {
        self.damaged(scale, primitives, changed, &[])
    }

    /// A frame with the damage a host would name for it; empty means all of it.
    fn damaged(
        &mut self,
        scale: f32,
        primitives: &[Primitive],
        changed: bool,
        damage: &[Rect],
    ) -> Vec<u8> {
        let scene = Scene {
            size: Size::new(SIDE as f32 / scale, SIDE as f32 / scale),
            primitives: primitives.to_vec(),
        };
        let view = self
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut frame = RenderFrame::new(
            &self.device,
            &self.queue,
            &view,
            [SIDE as u32; 2],
            scale,
            &scene,
            Color::WHITE,
        );
        frame.scene_changed = changed;
        frame.damage = damage;
        self.renderer.render_cached(frame).unwrap();
        readback(&self.device, &self.queue, &self.texture, SIDE, SIDE)
    }
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn quad(rect: Rect, color: Color) -> Primitive {
    Primitive::Quad {
        rect,
        color,
        radius: 0.0,
    }
}

fn layer(bounds: Rect, opacity: f32, transform: Affine) -> Primitive {
    Primitive::PushLayer {
        bounds,
        opacity,
        transform,
    }
}

#[track_caller]
fn assert_pixel(pixels: &[u8], x: usize, y: usize, expected: [u8; 3]) {
    let actual = &pixels[(y * SIDE + x) * 4..][..3];
    assert!(
        actual.iter().zip(expected).all(|(a, e)| a.abs_diff(e) <= 3),
        "pixel ({x}, {y}) is {actual:?}, expected {expected:?} ±3"
    );
}

/// sRGB encoding of a linear value, as the target stores it.
fn srgb(linear: f32) -> u8 {
    ((1.055 * linear.powf(1.0 / 2.4) - 0.055) * 255.0).round() as u8
}

#[test]
#[ignore = "requires a graphics adapter"]
fn layer_opacity_applies_to_the_group_not_each_child() {
    let mut gpu = Gpu::new();
    let pixels = gpu.render(
        1.0,
        &[
            layer(rect(10.0, 10.0, 100.0, 100.0), 0.5, Affine::IDENTITY),
            quad(rect(20.0, 20.0, 60.0, 60.0), RED),
            quad(rect(50.0, 50.0, 50.0, 50.0), BLUE),
            Primitive::PopLayer,
        ],
        true,
    );
    let half = srgb(0.5);
    // Blending is linear: half of an opaque color over white.
    assert_pixel(&pixels, 30, 30, [255, half, half]);
    // Red must not show through the blue that covers it inside the group.
    assert_pixel(&pixels, 65, 65, [half, half, 255]);
    assert_pixel(&pixels, 90, 90, [half, half, 255]);
    assert_pixel(&pixels, 5, 5, [255; 3]);
    assert_pixel(&pixels, 105, 30, [255; 3]);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn layer_transform_moves_scales_and_rotates_the_group() {
    let mut gpu = Gpu::new();
    let (red, white) = ([255, 0, 0], [255; 3]);

    let bounds = rect(10.0, 10.0, 20.0, 20.0);
    let pixels = gpu.render(
        1.0,
        &[
            layer(bounds, 1.0, Affine::translate(30.0, 15.0)),
            quad(bounds, RED),
            Primitive::PopLayer,
        ],
        true,
    );
    for (x, y, expected) in [
        (50, 35, red),
        (41, 35, red),
        (20, 20, white),
        (38, 35, white),
    ] {
        assert_pixel(&pixels, x, y, expected);
    }

    // The same translation is twice as many physical pixels at 2x.
    let bounds = rect(5.0, 5.0, 10.0, 10.0);
    let pixels = gpu.render(
        2.0,
        &[
            layer(bounds, 1.0, Affine::translate(20.0, 10.0)),
            quad(bounds, RED),
            Primitive::PopLayer,
        ],
        true,
    );
    for (x, y, expected) in [
        (60, 40, red),
        (52, 40, red),
        (20, 20, white),
        (46, 40, white),
    ] {
        assert_pixel(&pixels, x, y, expected);
    }

    let center = Point { x: 64.0, y: 64.0 };
    let bounds = rect(24.0, 24.0, 80.0, 80.0);
    let pixels = gpu.render(
        1.0,
        &[
            layer(bounds, 1.0, Affine::scale(0.5, 0.5).about(center)),
            quad(bounds, RED),
            Primitive::PopLayer,
        ],
        true,
    );
    for (x, y, expected) in [
        (64, 64, red),
        (47, 47, red),
        (81, 81, red),
        (40, 40, white),
        (88, 88, white),
    ] {
        assert_pixel(&pixels, x, y, expected);
    }

    // A wide bar becomes a tall one.
    let bounds = rect(14.0, 54.0, 100.0, 20.0);
    let pixels = gpu.render(
        1.0,
        &[
            layer(bounds, 1.0, Affine::rotate(90.0).about(center)),
            quad(bounds, RED),
            Primitive::PopLayer,
        ],
        true,
    );
    for (x, y, expected) in [
        (64, 64, red),
        (64, 20, red),
        (64, 108, red),
        (20, 64, white),
        (108, 64, white),
    ] {
        assert_pixel(&pixels, x, y, expected);
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn nested_layers_multiply_their_opacity() {
    let mut gpu = Gpu::new();
    let pixels = gpu.render(
        1.0,
        &[
            layer(rect(10.0, 10.0, 100.0, 100.0), 0.5, Affine::IDENTITY),
            layer(rect(20.0, 20.0, 80.0, 80.0), 0.5, Affine::IDENTITY),
            quad(rect(30.0, 30.0, 40.0, 40.0), RED),
            Primitive::PopLayer,
            Primitive::PopLayer,
        ],
        true,
    );
    // A quarter of opaque red over white.
    assert_pixel(&pixels, 50, 50, [255, srgb(0.75), srgb(0.75)]);
    assert_pixel(&pixels, 25, 25, [255; 3]);
    assert_eq!(gpu.renderer.stats().layer_passes, 2);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn opaque_identity_layer_renders_inline() {
    let mut gpu = Gpu::new();
    let content = [
        Primitive::Quad {
            rect: rect(10.0, 10.0, 70.0, 50.0),
            color: RED,
            radius: 8.0,
        },
        Primitive::Quad {
            rect: rect(40.0, 40.0, 60.0, 60.0),
            color: Color(0, 0, 255, 160),
            radius: 12.0,
        },
    ];
    let plain = gpu.render(1.0, &content, true);
    let wrapped = |opacity| {
        let mut primitives = vec![layer(
            rect(0.0, 0.0, 128.0, 128.0),
            opacity,
            Affine::IDENTITY,
        )];
        primitives.extend(content.iter().cloned());
        primitives.push(Primitive::PopLayer);
        primitives
    };
    let inline = gpu.render(1.0, &wrapped(1.0), true);
    assert!(plain == inline, "an opaque identity layer changed pixels");
    assert_eq!(gpu.renderer.stats().layer_passes, 0);
    assert_eq!(gpu.renderer.stats().layer_textures, 0);

    gpu.render(1.0, &wrapped(0.5), true);
    assert_eq!(gpu.renderer.stats().layer_passes, 1);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn text_moves_with_a_translated_layer() {
    let mut gpu = Gpu::new();
    let bounds = rect(4.0, 4.0, 60.0, 24.0);
    let pixels = gpu.render(
        1.0,
        &[
            layer(bounds, 1.0, Affine::translate(40.0, 60.0)),
            Primitive::Text {
                rect: bounds,
                text: "Ag 1".into(),
                font_size: 16.0,
                color: Color::rgb(0, 0, 0),
            },
            Primitive::PopLayer,
        ],
        true,
    );
    let ink = |inside: bool| {
        (0..SIDE * SIDE)
            .filter(|i| {
                ((44..104).contains(&(i % SIDE)) && (64..88).contains(&(i / SIDE))) == inside
            })
            .filter(|i| pixels[i * 4] < 128)
            .count()
    };
    assert!(ink(true) > 20, "expected glyphs in the translated layer");
    assert_eq!(ink(false), 0, "text stayed at its untranslated position");
}

#[test]
#[ignore = "requires a graphics adapter"]
fn cached_replay_and_pooled_textures_work_with_layers() {
    let mut gpu = Gpu::new();
    let scene = [
        quad(rect(0.0, 0.0, 64.0, 128.0), BLUE),
        layer(
            rect(10.0, 10.0, 40.0, 40.0),
            0.5,
            Affine::translate(30.0, 30.0),
        ),
        quad(rect(10.0, 10.0, 40.0, 40.0), RED),
        Primitive::Text {
            rect: rect(12.0, 12.0, 36.0, 20.0),
            text: "Ag".into(),
            font_size: 16.0,
            color: Color::WHITE,
        },
        Primitive::PopLayer,
    ];
    let first = gpu.render(1.0, &scene, true);
    assert_pixel(&first, 100, 100, [255; 3]);
    assert_pixel(&first, 75, 75, [255, srgb(0.5), srgb(0.5)]);
    let stats = gpu.renderer.stats();
    assert_eq!((stats.preparations, stats.layer_passes), (1, 1));
    assert_eq!((stats.layer_textures, stats.layer_texture_bytes), (1, 6400));

    let replayed = gpu.render(1.0, &scene, false);
    assert!(first == replayed, "cached replay changed pixels");
    let stats = gpu.renderer.stats();
    assert_eq!((stats.preparations, stats.layer_passes), (1, 2));

    let second = gpu.render(1.0, &scene, true);
    assert!(first == second, "a reused layer texture changed pixels");
    assert_eq!(gpu.renderer.stats().layer_textures, 1);

    // Unused textures are released after a few frames.
    for _ in 0..3 {
        gpu.render(1.0, &scene[..1], true);
    }
    assert_eq!(gpu.renderer.stats().layer_textures, 0);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn oversized_layers_render_at_a_capped_resolution() {
    let mut gpu = Gpu::new();
    let pixels = gpu.render(
        1.0,
        &[
            layer(rect(0.0, 0.0, 4000.0, 4000.0), 0.5, Affine::IDENTITY),
            quad(rect(0.0, 0.0, 100.0, 100.0), RED),
            Primitive::PopLayer,
        ],
        true,
    );
    assert_pixel(&pixels, 50, 50, [255, srgb(0.5), srgb(0.5)]);
    assert_pixel(&pixels, 120, 120, [255; 3]);
    // Twice the target per side, not 4000×4000.
    assert_eq!(gpu.renderer.stats().layer_texture_bytes, 256 * 256 * 4);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn a_scene_past_the_largest_buffer_draws_what_fits() {
    // The 64 KiB that reading the frame back takes holds 247 of these 400 quads.
    let mut gpu = Gpu::with_buffer_limit(64 * 1024);
    let grid: Vec<_> = (0..400)
        .map(|n| {
            let (x, y) = ((n % 20) as f32 * 6.0, (n / 20) as f32 * 6.0);
            quad(rect(x, y, 6.0, 6.0), RED)
        })
        .collect();
    let pixels = gpu.render(1.0, &grid, true);
    assert_pixel(&pixels, 3, 3, [255, 0, 0]);
    assert_pixel(&pixels, 117, 117, [255; 3]);
    assert_eq!(gpu.renderer.stats().quads, 247);
}

/// Four red then four blue 9.6 px `FiraMono` cells starting at x = 8, over a
/// green default colour that no glyph should use.
fn two_colour_block() -> Primitive {
    Primitive::RichText {
        rect: rect(8.0, 8.0, 112.0, 24.0),
        spans: vec![
            TextSpan::new("MMMM").color(RED),
            TextSpan::new("MMMM").color(BLUE),
        ],
        style: TextStyle {
            family: FontFamily::Monospace,
            ..TextStyle::default()
        },
        color: Color(0, 255, 0, 255),
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn rich_text_spans_keep_their_own_colours() {
    let mut gpu = Gpu::new();
    let pixels = gpu.render(1.0, &[two_colour_block()], true);
    let count = |matches: &dyn Fn(usize, [u8; 3]) -> bool| {
        (0..SIDE * SIDE)
            .filter(|i| {
                matches(
                    i % SIDE,
                    [pixels[i * 4], pixels[i * 4 + 1], pixels[i * 4 + 2]],
                )
            })
            .count()
    };
    let red = |[r, g, b]: [u8; 3]| r > 150 && g < 120 && b < 120;
    let blue = |[r, g, b]: [u8; 3]| b > 150 && r < 120 && g < 120;
    // The colour boundary is at x = 8 + 4 * 9.6 = 46.4.
    assert!(count(&|x, rgb| x < 47 && red(rgb)) > 40, "red span missing");
    assert!(
        count(&|x, rgb| x >= 46 && blue(rgb)) > 40,
        "blue span missing"
    );
    assert_eq!(
        count(&|x, rgb| x >= 48 && red(rgb)),
        0,
        "red ran into the blue span"
    );
    assert_eq!(
        count(&|x, rgb| x < 45 && blue(rgb)),
        0,
        "blue ran into the red span"
    );
    assert_eq!(
        count(&|_, [r, g, b]| g > r.saturating_add(40) && g > b.saturating_add(40)),
        0,
        "a glyph fell back to the default colour"
    );
}

#[test]
#[ignore = "requires a graphics adapter"]
fn cached_replay_of_rich_text_is_identical() {
    let mut gpu = Gpu::new();
    let scene = [
        quad(rect(0.0, 0.0, 128.0, 40.0), Color::rgb(30, 30, 30)),
        two_colour_block(),
    ];
    let first = gpu.render(1.0, &scene, true);
    let replayed = gpu.render(1.0, &scene, false);
    assert!(first == replayed, "cached replay changed pixels");
    assert_eq!(gpu.renderer.stats().preparations, 1);
    // A later preparation still finds the rich buffer (it stays in the active set).
    let again = gpu.render(1.0, &scene, true);
    assert!(
        first == again,
        "re-preparing the same rich block changed pixels"
    );
}

/// A raster image from straight RGBA texels.
fn raster(width: u32, height: u32, texel: impl Fn(u32, u32) -> [u8; 4]) -> Image {
    let mut pixels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            pixels.extend(texel(x, y));
        }
    }
    Image::from_rgba8(width, height, pixels).unwrap()
}

fn rect_of(image: &Image) -> Rect {
    let size = image.size();
    rect(0.0, 0.0, size.width, size.height)
}

fn picture(rect: Rect, image: &Image) -> Primitive {
    Primitive::Image {
        rect,
        image: image.clone(),
        source: rect_of(image),
        tint: None,
        radius: 0.0,
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn images_show_their_texels_in_the_colours_quads_have() {
    let mut gpu = Gpu::new();
    let colours = [
        Color::rgb(200, 0, 0),
        Color::rgb(0, 180, 0),
        Color::rgb(0, 0, 220),
        Color::rgb(240, 200, 40),
    ];
    let image = raster(2, 2, |x, y| {
        let Color(r, g, b, a) = colours[(y * 2 + x) as usize];
        [r, g, b, a]
    });
    let mut primitives = vec![picture(rect(10.0, 10.0, 40.0, 40.0), &image)];
    for (index, colour) in colours.iter().enumerate() {
        primitives.push(quad(
            rect(70.0, 10.0 + 12.0 * index as f32, 10.0, 10.0),
            *colour,
        ));
    }
    let pixels = gpu.render(1.0, &primitives, true);
    for (index, Color(r, g, b, _)) in colours.into_iter().enumerate() {
        // Outside the texel centres, where filtering has nothing to blend.
        let (x, y) = (15 + 30 * (index % 2), 15 + 30 * (index / 2));
        assert_pixel(&pixels, x, y, [r, g, b]);
        let (qx, qy) = (75, 15 + 12 * index);
        assert_eq!(
            pixels[(y * SIDE + x) * 4..][..4],
            pixels[(qy * SIDE + qx) * 4..][..4],
            "texel {index} differs from a quad of its colour"
        );
    }
    // One texel as the source fills the rectangle edge to edge with its colour.
    let pixels = gpu.render(
        1.0,
        &[Primitive::Image {
            rect: rect(10.0, 10.0, 40.0, 40.0),
            image,
            source: rect(1.0, 0.0, 1.0, 1.0),
            tint: None,
            radius: 0.0,
        }],
        true,
    );
    for (x, y) in [(12, 12), (30, 30), (47, 47), (12, 47)] {
        assert_pixel(&pixels, x, y, [0, 180, 0]);
    }
    assert_eq!(gpu.renderer.stats().image_uploads, 1);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn tint_recolours_opaque_texels_and_radius_rounds_the_rectangle() {
    let mut gpu = Gpu::new();
    // The left half is an opaque white glyph, the right half is empty.
    let icon = raster(4, 4, |x, _| if x < 2 { [255; 4] } else { [0; 4] });
    let tinted = |rect, tint| Primitive::Image {
        rect,
        image: icon.clone(),
        source: rect_of(&icon),
        tint: Some(tint),
        radius: 0.0,
    };
    let photo = raster(2, 2, |_, _| [0, 0, 255, 255]);
    let pixels = gpu.render(
        1.0,
        &[
            quad(rect(0.0, 0.0, 128.0, 60.0), RED),
            tinted(rect(10.0, 10.0, 40.0, 40.0), BLUE),
            tinted(rect(10.0, 70.0, 40.0, 40.0), Color(0, 0, 255, 128)),
            Primitive::Image {
                rect: rect(70.0, 70.0, 40.0, 40.0),
                image: photo.clone(),
                source: rect_of(&photo),
                tint: None,
                radius: 14.0,
            },
        ],
        true,
    );
    assert_pixel(&pixels, 15, 30, [0, 0, 255]);
    assert_pixel(&pixels, 45, 30, [255, 0, 0]);
    // A translucent tint keeps the shape and scales its alpha.
    let rest = srgb(1.0 - 128.0 / 255.0);
    assert_pixel(&pixels, 15, 90, [rest, rest, 255]);
    assert_pixel(&pixels, 45, 90, [255; 3]);
    assert_pixel(&pixels, 90, 90, [0, 0, 255]);
    assert_pixel(&pixels, 90, 72, [0, 0, 255]);
    for (x, y) in [(71, 71), (108, 71), (71, 108), (108, 108)] {
        assert_pixel(&pixels, x, y, [255; 3]);
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn atlas_neighbours_do_not_bleed_and_share_a_draw() {
    let mut gpu = Gpu::new();
    let red = raster(4, 4, |_, _| [255, 0, 0, 255]);
    let blue = raster(4, 4, |_, _| [0, 0, 255, 255]);
    let green = raster(4, 4, |_, _| [0, 255, 0, 255]);
    let pixels = gpu.render(
        1.0,
        &[
            picture(rect(10.0, 10.0, 40.0, 40.0), &red),
            picture(rect(50.0, 10.0, 40.0, 40.0), &blue),
            picture(rect(10.0, 60.0, 40.0, 40.0), &green),
            picture(rect(60.0, 60.0, 40.0, 40.0), &blue),
        ],
        true,
    );
    // Ten pixels per texel: bleeding would tint the outer five.
    for y in [12, 30, 47] {
        assert_pixel(&pixels, 12, y, [255, 0, 0]);
        assert_pixel(&pixels, 47, y, [255, 0, 0]);
        assert_pixel(&pixels, 52, y, [0, 0, 255]);
        assert_pixel(&pixels, 87, y, [0, 0, 255]);
    }
    for (x, y) in [(12, 62), (47, 62), (12, 97), (47, 97), (30, 80)] {
        assert_pixel(&pixels, x, y, [0, 255, 0]);
    }
    for (x, y) in [(62, 62), (97, 97)] {
        assert_pixel(&pixels, x, y, [0, 0, 255]);
    }
    let stats = gpu.renderer.stats();
    assert_eq!((stats.atlas_pages, stats.image_textures), (1, 0));
    assert_eq!(stats.image_uploads, 3, "the second blue picture is cached");
    assert_eq!(stats.image_draws, 1, "one page under one clip is one draw");
}

#[test]
#[ignore = "requires a graphics adapter"]
fn square_quads_that_abut_leave_no_seam() {
    let mut gpu = Gpu::new();
    // The rows of a selection: 21 logical pixels each, so at 125% they meet
    // between device pixels.
    let rows: Vec<Primitive> = (0..3)
        .map(|n| quad(rect(10.0, 10.0 + n as f32 * 21.0, 40.0, 21.0), RED))
        .collect();
    for scale in [1.0, 1.25] {
        let pixels = gpu.render(scale, &rows, true);
        let inside = |logical: f32| (logical * scale) as usize;
        for y in inside(11.0)..inside(72.0) {
            assert_pixel(&pixels, inside(30.0), y, [255, 0, 0]);
        }
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn a_square_quad_thinner_than_a_pixel_does_not_vanish() {
    let mut gpu = Gpu::new();
    // Neither holds the centre of a pixel.
    let lines = [
        quad(rect(30.6, 10.0, 0.4, 40.0), RED),
        quad(rect(50.0, 30.6, 40.0, 0.4), RED),
    ];
    let pixels = gpu.render(1.0, &lines, true);
    for (name, x, y) in [("upright", 30, 20), ("flat", 70, 30)] {
        // On white, the less green is left the more red covers.
        let green = pixels[(y * SIDE + x) * 4 + 1];
        // Part of a pixel's worth of it: seen, and not as heavy as a whole.
        assert!((60..230).contains(&green), "{name}: {green}");
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn a_gradient_thinner_than_a_pixel_does_not_vanish() {
    let mut gpu = Gpu::new();
    // Neither holds the centre of a pixel.
    let lines = [rect(30.6, 10.0, 0.4, 40.0), rect(50.0, 30.6, 40.0, 0.4)].map(|area| {
        Primitive::Gradient {
            rect: area,
            radius: 0.0,
            from: point(0.0, 0.0),
            to: point(1.0, 1.0),
            stops: vec![stop(0.0, RED), stop(1.0, RED)],
            radial: false,
        }
    });
    let pixels = gpu.render(1.0, &lines, true);
    for (name, x, y) in [("upright", 30, 20), ("flat", 70, 30)] {
        let green = pixels[(y * SIDE + x) * 4 + 1];
        assert!((60..230).contains(&green), "{name}: {green}");
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn a_path_with_no_move_is_drawn_whole_from_the_origin() {
    let mut gpu = Gpu::new();
    let mut path = Path::new();
    path.line_to(point(100.0, 100.0));
    let pixels = gpu.render(
        1.0,
        &[Primitive::Path {
            path,
            fill: None,
            stroke: Some(Stroke {
                width: 8.0,
                color: RED,
                ..Stroke::default()
            }),
        }],
        true,
    );
    assert_pixel(&pixels, 20, 20, [255, 0, 0]);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn a_dot_on_a_stroke_does_not_cut_a_hole_in_it() {
    let mut gpu = Gpu::new();
    for cap in [Cap::Square, Cap::Round] {
        let mut path = Path::new();
        path.move_to(point(20.0, 40.0)).line_to(point(108.0, 40.0));
        path.move_to(point(60.0, 40.0)).close();
        let pixels = gpu.render(
            1.0,
            &[Primitive::Path {
                path,
                fill: None,
                stroke: Some(Stroke {
                    width: 20.0,
                    color: RED,
                    cap,
                    ..Stroke::default()
                }),
            }],
            true,
        );
        for (x, y) in [(60, 40), (55, 35), (65, 45)] {
            assert_pixel(&pixels, x, y, [255, 0, 0]);
        }
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn a_mitre_of_a_hairline_is_not_cut_off() {
    let mut gpu = Gpu::new();
    let mut path = Path::new();
    path.move_to(point(20.0, 60.5))
        .line_to(point(80.0, 64.5))
        .line_to(point(20.0, 68.5));
    let pixels = gpu.render(
        1.0,
        &[Primitive::Path {
            path,
            fill: None,
            stroke: Some(Stroke {
                width: 0.1,
                color: RED,
                miter_limit: 20.0,
                ..Stroke::default()
            }),
        }],
        true,
    );
    // Drawn a pixel wide, its mitre runs seven pixels past the point.
    let green = pixels[(64 * SIDE + 84) * 4 + 1];
    assert!(green < 254, "{green}");
}

#[test]
#[ignore = "requires a graphics adapter"]
fn square_images_that_abut_leave_no_seam() {
    let mut gpu = Gpu::new();
    let white = raster(4, 4, |_, _| [255, 255, 255, 255]);
    // Nine-slice pieces meet at whole and at fractional device pixels.
    for scale in [1.0, 1.25] {
        let pixels = gpu.render(
            scale,
            &[
                picture(rect(10.0, 10.0, 12.0, 30.0), &white),
                picture(rect(22.0, 10.0, 21.5, 30.0), &white),
                picture(rect(43.5, 10.0, 20.0, 30.0), &white),
                picture(rect(10.0, 40.0, 53.5, 12.5), &white),
            ],
            true,
        );
        let inside = |logical: f32| (logical * scale) as usize;
        for x in inside(11.0)..inside(62.0) {
            for y in inside(11.0)..inside(51.0) {
                assert_pixel(&pixels, x, y, [255, 255, 255]);
            }
        }
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn large_images_get_their_own_texture_and_the_budget_evicts_idle_ones() {
    let mut gpu = Gpu::new();
    let small = raster(8, 8, |_, _| [255, 0, 0, 255]);
    // A new large image each frame, as a slideshow would produce, drawn at its
    // own size: drawn far smaller, it would be filtered down into the atlas.
    let frame = |gpu: &mut Gpu| {
        let large = raster(1024, 1024, |x, _| {
            if x < 32 {
                [0, 0, 255, 255]
            } else {
                [0, 255, 0, 255]
            }
        });
        let pixels = gpu.render(
            1.0,
            &[
                picture(rect(0.0, 0.0, 1024.0, 1024.0), &large),
                picture(rect(70.0, 0.0, 20.0, 20.0), &small),
            ],
            true,
        );
        assert_pixel(&pixels, 16, 32, [0, 0, 255]);
        assert_pixel(&pixels, 48, 32, [0, 255, 0]);
        assert_pixel(&pixels, 80, 10, [255, 0, 0]);
        gpu.renderer.stats()
    };
    let stats = frame(&mut gpu);
    assert_eq!((stats.atlas_pages, stats.image_textures), (1, 1));
    assert_eq!(stats.image_draws, 2);
    assert_eq!(stats.image_bytes, (2048 * 2048 + 1024 * 1024) * 4);
    // A page and two large images fit 24 MiB; idle ones go once it is exceeded.
    gpu.renderer.set_image_budget(24 << 20);
    frame(&mut gpu);
    let stats = frame(&mut gpu);
    assert_eq!(stats.image_textures, 3);
    let stats = frame(&mut gpu);
    assert_eq!((stats.atlas_pages, stats.image_textures), (1, 2));
    assert_eq!(stats.image_uploads, 5, "the small image was uploaded once");
}

#[test]
#[ignore = "requires a graphics adapter"]
fn images_drawn_far_below_their_size_are_filtered_and_one_to_one_is_not() {
    let mut gpu = Gpu::new();
    // White where `x + y` is even, black elsewhere: detail one pixel wide.
    let checkerboard = |side| {
        raster(side, side, |x, y| {
            if (x + y) % 2 == 0 {
                [255; 4]
            } else {
                [0, 0, 0, 255]
            }
        })
    };
    let (medium, large, one) = (checkerboard(512), checkerboard(1024), checkerboard(32));
    let neighbour = raster(8, 8, |_, _| [255, 0, 0, 255]);
    let pixels = gpu.render(
        1.0,
        &[
            picture(rect(2.0, 2.0, 60.0, 60.0), &medium),
            picture(rect(66.0, 2.0, 60.0, 60.0), &large),
            picture(rect(2.0, 70.0, 32.0, 32.0), &one),
            picture(rect(40.0, 70.0, 20.0, 20.0), &neighbour),
        ],
        true,
    );
    // 512 and 1024 texels in 60 pixels: the sampling phase drifts from pixel
    // to pixel, so unfiltered one-pixel detail comes out as noise. Filtered, it
    // is half black and half white in linear light: sRGB 188 to the very edge,
    // with no red from the neighbour sharing the page.
    for x in (2..62).chain(66..126) {
        for y in 2..62 {
            let pixel = &pixels[(y * SIDE + x) * 4..][..3];
            assert!(
                pixel.iter().all(|channel| channel.abs_diff(188) <= 8),
                "pixel ({x}, {y}) is {pixel:?}"
            );
        }
    }
    // Drawn at its own size the same pattern is left alone.
    assert_pixel(&pixels, 2, 70, [255; 3]);
    assert_pixel(&pixels, 3, 70, [0; 3]);
    assert_pixel(&pixels, 3, 71, [255; 3]);
    assert_pixel(&pixels, 45, 80, [255, 0, 0]);
    // Only the sizes that were drawn are uploaded, all into the one page: the
    // 1024 by 1024 original, over the atlas limit, never reaches the GPU.
    let stats = gpu.renderer.stats();
    assert_eq!((stats.atlas_pages, stats.image_textures), (1, 0));
    assert_eq!(stats.image_bytes, 2048 * 2048 * 4);
    assert_eq!(stats.image_uploads, 4);
}

struct Solid(std::sync::Arc<std::sync::Mutex<Vec<(u32, u32)>>>);

impl VectorImage for Solid {
    fn size(&self) -> Size {
        Size::new(10.0, 10.0)
    }
    fn rasterize(&self, width: u32, height: u32) -> Vec<u8> {
        self.0.lock().unwrap().push((width, height));
        [0, 0, 255, 255].repeat((width * height) as usize)
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn vector_images_rasterize_for_the_pixels_they_cover_and_replay_from_cache() {
    let mut gpu = Gpu::new();
    let sizes = std::sync::Arc::default();
    let vector = Image::from_vector(Solid(std::sync::Arc::clone(&sizes)));
    let small = [picture(rect(5.0, 5.0, 20.0, 20.0), &vector)];
    let pixels = gpu.render(2.0, &small, true);
    assert_pixel(&pixels, 30, 30, [0, 0, 255]);
    assert_pixel(&pixels, 60, 60, [255; 3]);
    gpu.render(2.0, &small, true);
    assert_eq!(*sizes.lock().unwrap(), [(40, 40)]);
    let large = [picture(rect(5.0, 5.0, 30.0, 30.0), &vector)];
    let first = gpu.render(2.0, &large, true);
    assert_eq!(*sizes.lock().unwrap(), [(40, 40), (60, 60)]);
    let stats = gpu.renderer.stats();
    let replay = gpu.render(2.0, &large, false);
    assert_eq!(first, replay);
    assert_pixel(&replay, 60, 60, [0, 0, 255]);
    assert_eq!(gpu.renderer.stats().preparations, stats.preparations);
    assert_eq!(gpu.renderer.stats().image_uploads, 2);
    assert_eq!(sizes.lock().unwrap().len(), 2);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn images_composite_inside_layers_and_keep_painters_order() {
    let mut gpu = Gpu::new();
    let red = raster(2, 2, |_, _| [255, 0, 0, 255]);
    let green = Color::rgb(0, 255, 0);
    let pixels = gpu.render(
        1.0,
        &[
            layer(rect(0.0, 0.0, 60.0, 60.0), 0.5, Affine::IDENTITY),
            picture(rect(10.0, 10.0, 40.0, 40.0), &red),
            Primitive::PopLayer,
            quad(rect(70.0, 10.0, 50.0, 50.0), BLUE),
            picture(rect(80.0, 20.0, 30.0, 30.0), &red),
            quad(rect(95.0, 35.0, 25.0, 25.0), green),
            Primitive::PushClip(rect(10.0, 70.0, 20.0, 20.0)),
            picture(rect(10.0, 70.0, 40.0, 40.0), &red),
            Primitive::PopClip,
        ],
        true,
    );
    let half = srgb(0.5);
    assert_pixel(&pixels, 30, 30, [255, half, half]);
    assert_pixel(&pixels, 55, 55, [255; 3]);
    assert_pixel(&pixels, 75, 15, [0, 0, 255]);
    assert_pixel(&pixels, 85, 25, [255, 0, 0]);
    assert_pixel(&pixels, 100, 40, [0, 255, 0]);
    assert_pixel(&pixels, 115, 55, [0, 255, 0]);
    // The clip scissors the image.
    assert_pixel(&pixels, 20, 80, [255, 0, 0]);
    assert_pixel(&pixels, 40, 80, [255; 3]);
    assert_pixel(&pixels, 20, 100, [255; 3]);
}

/// A quad, and a half-transparent layer holding another: two passes.
fn layered_scene() -> [Primitive; 4] {
    [
        quad(rect(0.0, 0.0, 64.0, 128.0), BLUE),
        layer(rect(10.0, 10.0, 40.0, 40.0), 0.5, Affine::IDENTITY),
        quad(rect(10.0, 10.0, 40.0, 40.0), RED),
        Primitive::PopLayer,
    ]
}

#[test]
#[ignore = "requires a graphics adapter"]
fn profiled_frames_report_gpu_pass_times_where_the_adapter_has_timestamps() {
    let mut gpu = Gpu::with_features(wgpu::Features::TIMESTAMP_QUERY);
    gpu.renderer.set_profiling(true);
    assert!(gpu.renderer.profiling());
    let scene = layered_scene();
    // `render` waits for its own readback, so earlier frames' timestamps are
    // mapped by the time the next frame collects them.
    for frame in 0..8 {
        gpu.render(1.0, &scene, frame == 0);
    }
    if !gpu.renderer.timestamps_supported() {
        // Mesa's lavapipe, which the CI job runs on, has them: there a pass
        // without them would leave the timestamp path untested.
        assert!(
            std::env::var_os("CI").is_none(),
            "the adapter has no TIMESTAMP_QUERY, so no GPU time was measured"
        );
        println!("timestamp path: adapter has no TIMESTAMP_QUERY, no GPU times");
        assert!(gpu.renderer.gpu_profile().is_none());
        assert_eq!(gpu.renderer.stats().memory.profiling, 0);
        return;
    }
    let profile = gpu.renderer.gpu_profile().expect("a finished profile");
    println!("timestamp path: queries, {profile:?}");
    let labels: Vec<&str> = profile
        .passes
        .iter()
        .map(|pass| pass.label.as_str())
        .collect();
    assert_eq!(labels, ["layer 40x40", "main"]);
    assert!(profile.frame >= 1 && profile.frame < 8);
    let sum: std::time::Duration = profile.passes.iter().map(|pass| pass.duration).sum();
    assert!(!profile.total.is_zero() && profile.total >= sum / 2);
    assert!(profile.total < std::time::Duration::from_secs(1));
    // One resolve buffer and at most four readbacks of 512 bytes.
    let stats = gpu.renderer.stats();
    assert!((1024..=2560).contains(&stats.memory.profiling));

    gpu.renderer.set_profiling(false);
    assert!(gpu.renderer.gpu_profile().is_none());
    assert_eq!(gpu.renderer.stats().memory.profiling, 0);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn profiling_on_a_device_without_timestamps_draws_and_reports_no_times() {
    // What a host gets when the adapter lacks the feature or did not ask.
    let mut gpu = Gpu::new();
    gpu.renderer.set_profiling(true);
    assert!(!gpu.renderer.timestamps_supported());
    let scene = layered_scene();
    let first = gpu.render(1.0, &scene, true);
    for _ in 0..4 {
        assert!(first == gpu.render(1.0, &scene, false), "replay changed");
    }
    assert!(gpu.renderer.gpu_profile().is_none());
    let stats = gpu.renderer.stats();
    assert_eq!(stats.memory.profiling, 0);
    // Counters and memory do not need timestamps.
    assert!(stats.draw_calls > 0 && stats.memory.total > 0);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn without_profiling_there_is_no_profile_and_replays_stay_identical() {
    let mut gpu = Gpu::with_features(wgpu::Features::TIMESTAMP_QUERY);
    assert!(!gpu.renderer.profiling());
    let scene = layered_scene();
    let first = gpu.render(1.0, &scene, true);
    for _ in 0..4 {
        assert!(first == gpu.render(1.0, &scene, false), "replay changed");
        assert!(gpu.renderer.gpu_profile().is_none());
    }
    let stats = gpu.renderer.stats();
    assert_eq!((stats.frames, stats.preparations), (5, 1));
    assert_eq!(stats.memory.profiling, 0);
    // Profiling does not change the picture either.
    gpu.renderer.set_profiling(true);
    assert!(first == gpu.render(1.0, &scene, false), "profiling changed");
}

#[test]
#[ignore = "requires a graphics adapter"]
fn memory_is_counted_by_category_and_the_peak_survives_eviction() {
    #[track_caller]
    fn consistent(gpu: &Gpu) -> glassmere_render_wgpu::MemoryStats {
        let memory = gpu.renderer.stats().memory;
        assert_eq!(memory.glyph_atlas, None, "glyphon does not say");
        assert_eq!(
            memory.total,
            memory.buffers
                + memory.image_atlas
                + memory.image_textures
                + memory.layers
                + memory.canvas
                + memory.profiling
        );
        assert!(memory.peak >= memory.total);
        memory
    }
    let mut gpu = Gpu::new();
    gpu.render(1.0, &[quad(rect(0.0, 0.0, 8.0, 8.0), RED)], true);
    let quads = consistent(&gpu);
    assert!(quads.buffers > 0);
    assert_eq!(
        (quads.image_atlas, quads.image_textures, quads.layers),
        (0, 0, 0)
    );

    gpu.render(1.0, &layered_scene(), true);
    assert_eq!(consistent(&gpu).layers, 40 * 40 * 4);

    let small = raster(8, 8, |_, _| [255, 0, 0, 255]);
    let frame = |gpu: &mut Gpu| {
        let large = raster(1024, 1024, |_, _| [0, 0, 255, 255]);
        gpu.render(
            1.0,
            &[
                picture(rect(0.0, 0.0, 1024.0, 1024.0), &large),
                picture(rect(70.0, 0.0, 20.0, 20.0), &small),
            ],
            true,
        );
        consistent(gpu)
    };
    let images = frame(&mut gpu);
    assert_eq!(images.image_atlas, 2048 * 2048 * 4);
    assert_eq!(images.image_textures, 1024 * 1024 * 4);
    assert!(images.total > quads.total);

    gpu.renderer.set_image_budget(24 << 20);
    frame(&mut gpu);
    let full = frame(&mut gpu);
    assert_eq!(full.image_textures, 3 * 1024 * 1024 * 4);
    let evicted = frame(&mut gpu);
    assert_eq!(evicted.image_textures, 2 * 1024 * 1024 * 4);
    assert!(evicted.total < full.total);
    assert!(evicted.peak >= full.total && evicted.peak > evicted.total);

    gpu.renderer.reset_peak();
    let memory = gpu.renderer.stats().memory;
    assert_eq!(memory.peak, memory.total);

    // The driver's view of the whole device, where the backend has one.
    match Renderer::driver_memory(&gpu.device) {
        Some(driver) => {
            println!("driver memory: {driver:?}");
            assert!(driver.reserved >= driver.allocated && driver.allocations > 0);
            assert!(driver.allocated >= memory.total);
        }
        None => println!("driver memory: this backend has no allocator report"),
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn draw_calls_quads_and_passes_match_a_known_scene() {
    let mut gpu = Gpu::new();
    let image = raster(8, 8, |_, _| [255, 0, 0, 255]);
    let mut scene = layered_scene().to_vec();
    scene.push(Primitive::Text {
        rect: rect(70.0, 40.0, 50.0, 20.0),
        text: "Ag".into(),
        font_size: 16.0,
        color: Color(0, 0, 0, 255),
    });
    scene.push(picture(rect(70.0, 0.0, 20.0, 20.0), &image));
    gpu.render(1.0, &scene, true);
    let stats = gpu.renderer.stats();
    // Two quads, one text batch, one image batch and the layer's composite.
    assert_eq!(
        (stats.quads, stats.text_batches, stats.image_draws),
        (2, 1, 1)
    );
    assert_eq!((stats.draw_calls, stats.passes), (5, 2));
}

#[test]
#[ignore = "requires a graphics adapter"]
fn damage_redraws_only_its_rectangles_and_keeps_the_rest() {
    let mut gpu = Gpu::new();
    let all = [rect(0.0, 0.0, SIDE as f32, SIDE as f32)];
    let a = [quad(rect(8.0, 8.0, 40.0, 40.0), RED)];
    let b = [quad(rect(70.0, 70.0, 40.0, 40.0), BLUE)];
    // Until a host names damage there is no canvas and nothing changes.
    let plain_a = gpu.render(1.0, &a, true);
    let plain_b = gpu.render(1.0, &b, true);
    let stats = gpu.renderer.stats();
    assert_eq!(
        (stats.memory.canvas, stats.redrawn),
        (0, (SIDE * SIDE) as u64)
    );

    // The first damaged frame has nothing to keep, so it draws the lot.
    let canvas_a = gpu.damaged(1.0, &a, true, &all);
    let stats = gpu.renderer.stats();
    assert_eq!(stats.redrawn, (SIDE * SIDE) as u64);
    assert_eq!(stats.memory.canvas, (SIDE * SIDE * 4) as u64);
    assert!(stats.memory.total > stats.memory.canvas);
    assert!(
        canvas_a == plain_a,
        "the canvas lost colour on its way over"
    );

    // Damage over the top left quarter of B's quad, and nowhere else.
    let mixed = gpu.damaged(1.0, &b, true, &[rect(64.0, 64.0, 32.0, 32.0)]);
    assert_eq!(gpu.renderer.stats().redrawn, 32 * 32);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at = (y * SIDE + x) * 4;
            let damaged = (64..96).contains(&x) && (64..96).contains(&y);
            let (expected, scene) = match damaged {
                true => (&plain_b, 'B'),
                false => (&plain_a, 'A'),
            };
            assert_eq!(
                mixed[at..at + 4],
                expected[at..at + 4],
                "pixel ({x}, {y}) is not scene {scene}"
            );
        }
    }
    // The rest of B is absent, and A survived where B did not reach it.
    assert_pixel(&mixed, 80, 80, [0, 0, 255]);
    assert_pixel(&mixed, 105, 105, [255; 3]);
    assert_pixel(&mixed, 20, 20, [255, 0, 0]);

    // Empty damage means everything changed.
    let full = gpu.damaged(1.0, &b, true, &[]);
    assert_eq!(gpu.renderer.stats().redrawn, (SIDE * SIDE) as u64);
    assert!(full == plain_b, "an undamaged frame is not a full redraw");

    // Rectangles that touch are one region, so a pixel between them is
    // redrawn too.
    let mixed = gpu.damaged(
        1.0,
        &a,
        true,
        &[rect(8.0, 8.0, 20.0, 20.0), rect(28.0, 28.0, 20.0, 20.0)],
    );
    assert_eq!(gpu.renderer.stats().redrawn, 40 * 40);
    assert_pixel(&mixed, 40, 10, [255, 0, 0]);
    assert_pixel(&mixed, 80, 80, [0, 0, 255]);
    assert_pixel(&mixed, 60, 60, [255; 3]);
}

/// Two small changes far apart redraw two small regions: the page between
/// them, which differs from the new scene but is not named, keeps what it had.
#[test]
#[ignore = "requires a graphics adapter"]
fn damage_far_apart_redraws_two_regions_and_not_the_box_between() {
    let mut gpu = Gpu::new();
    let all = [rect(0.0, 0.0, SIDE as f32, SIDE as f32)];
    let (top, bottom) = (rect(8.0, 8.0, 16.0, 16.0), rect(104.0, 104.0, 16.0, 16.0));
    let scene = |corner: Color, middle: Color| {
        [
            quad(top, corner),
            quad(bottom, corner),
            quad(rect(48.0, 48.0, 32.0, 32.0), middle),
        ]
    };
    let (a, b) = (scene(RED, RED), scene(BLUE, BLUE));
    let plain_a = gpu.render(1.0, &a, true);
    let plain_b = gpu.render(1.0, &b, true);
    gpu.damaged(1.0, &a, true, &all);
    let mixed = gpu.damaged(1.0, &b, true, &[top, bottom]);
    // Two regions of 16 by 16, where their union would be 112 by 112.
    assert_eq!(gpu.renderer.stats().redrawn, 2 * 16 * 16);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at = (y * SIDE + x) * 4;
            let named = |region: Rect| {
                (region.x as usize..(region.x + region.width) as usize).contains(&x)
                    && (region.y as usize..(region.y + region.height) as usize).contains(&y)
            };
            let (expected, scene) = match named(top) || named(bottom) {
                true => (&plain_b, 'B'),
                false => (&plain_a, 'A'),
            };
            assert_eq!(
                mixed[at..at + 4],
                expected[at..at + 4],
                "pixel ({x}, {y}) is not scene {scene}"
            );
        }
    }
    assert_pixel(&mixed, 12, 12, [0, 0, 255]);
    assert_pixel(&mixed, 110, 110, [0, 0, 255]);
    assert_pixel(&mixed, 60, 60, [255, 0, 0]);
}

/// Rectangles past the cap are joined, never dropped: a frame whose only
/// changes are inside twenty scattered ones, one overlapping another, is the
/// frame drawn whole.
#[test]
#[ignore = "requires a graphics adapter"]
fn scattered_damage_is_joined_past_the_cap_and_none_of_it_is_lost() {
    let mut gpu = Gpu::new();
    let all = [rect(0.0, 0.0, SIDE as f32, SIDE as f32)];
    let spots: Vec<Rect> = (0..20)
        .map(|index| {
            rect(
                (index % 5) as f32 * 24.0 + 2.0,
                (index / 5) as f32 * 30.0 + 2.0,
                8.0,
                8.0,
            )
        })
        .chain([rect(6.0, 6.0, 12.0, 12.0)])
        .collect();
    let spotted = |color: Color| {
        spots
            .iter()
            .map(|spot| quad(*spot, color))
            .collect::<Vec<_>>()
    };
    let plain = gpu.render(1.0, &spotted(BLUE), true);
    gpu.damaged(1.0, &spotted(RED), true, &all);
    let scattered = gpu.damaged(1.0, &spotted(BLUE), true, &spots);
    assert!(scattered == plain, "a scattered frame is not the full one");
    let redrawn = gpu.renderer.stats().redrawn;
    assert!(redrawn < (SIDE * SIDE) as u64 / 2, "redrew {redrawn}");
}

#[test]
#[ignore = "requires a graphics adapter"]
fn a_resized_target_redraws_in_full_however_small_the_damage() {
    const SMALL: usize = 64;
    let mut gpu = Gpu::new();
    let all = [rect(0.0, 0.0, SIDE as f32, SIDE as f32)];
    // A canvas holding a red frame at the old size.
    gpu.damaged(1.0, &[quad(all[0], RED)], true, &all);
    assert_eq!(
        gpu.renderer.stats().memory.canvas,
        (SIDE * SIDE * 4) as u64,
        "the canvas is the size of the target"
    );

    let small = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("resized target"),
        size: wgpu::Extent3d {
            width: SMALL as u32,
            height: SMALL as u32,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let scene = Scene {
        size: Size::new(SMALL as f32, SMALL as f32),
        primitives: vec![quad(rect(0.0, 0.0, 10.0, 10.0), BLUE)],
    };
    let view = small.create_view(&wgpu::TextureViewDescriptor::default());
    let mut frame = RenderFrame::new(
        &gpu.device,
        &gpu.queue,
        &view,
        [SMALL as u32; 2],
        1.0,
        &scene,
        Color::WHITE,
    );
    let damage = [rect(0.0, 0.0, 4.0, 4.0)];
    frame.damage = &damage;
    gpu.renderer.render_cached(frame).unwrap();
    let stats = gpu.renderer.stats();
    assert_eq!(stats.redrawn, (SMALL * SMALL) as u64);
    assert_eq!(stats.memory.canvas, (SMALL * SMALL * 4) as u64);
    let pixels = readback(&gpu.device, &gpu.queue, &small, SMALL, SMALL);
    for y in 0..SMALL {
        for x in 0..SMALL {
            let [r, g, b, a] = pixels[(y * SMALL + x) * 4..][..4] else {
                unreachable!()
            };
            // Blue on white: the two dim channels move together and blue stays
            // full. A kept pixel of the red frame would have neither.
            assert_eq!(
                (r == g, b, a),
                (true, 255, 255),
                "({x}, {y}) is {r} {g} {b}"
            );
        }
    }
    // Drawn whole: the quad reaches well past the damage, and where the old
    // frame was red the new one is its own white.
    assert_eq!(pixels[(2 * SMALL + 7) * 4..][..4], [0, 0, 255, 255]);
    assert_eq!(pixels[(40 * SMALL + 40) * 4..][..4], [255; 4]);
}

fn point(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn stop(at: f32, color: Color) -> GradientStop {
    GradientStop { at, color }
}

/// A ramp mixes where it is told to, and it mixes light: half red and half blue
/// is (188, 0, 188), a value an sRGB mix of the two would never reach.
#[test]
#[ignore = "requires a graphics adapter"]
fn linear_gradient_mixes_its_stops_in_linear_light() {
    let mut gpu = Gpu::new();
    let band = rect(24.0, 24.0, 81.0, 40.0);
    let round = rect(24.0, 72.0, 40.0, 40.0);
    let across = |rect, radius| Primitive::Gradient {
        rect,
        radius,
        from: point(0.0, 0.0),
        to: point(1.0, 0.0),
        stops: vec![stop(0.0, RED), stop(1.0, BLUE)],
        radial: false,
    };
    let pixels = gpu.render(1.0, &[across(band, 0.0), across(round, 20.0)], true);
    assert_eq!(gpu.renderer.stats().gradients, 2);
    // Half of each, in linear light: an sRGB mix would give (128, 0, 128).
    assert_pixel(&pixels, 64, 44, [188, 0, 188]);
    // Clear of the boundary pixels, which the rounded-box coverage softens
    // exactly as it does a quad's.
    for x in [26, 44, 64, 84, 102] {
        let at = (x as f32 + 0.5 - band.x) / band.width;
        assert_pixel(&pixels, x, 44, [srgb(1.0 - at), 0, srgb(at)]);
    }
    // The ramp runs along x alone.
    assert_pixel(&pixels, 64, 25, [188, 0, 188]);
    assert_pixel(&pixels, 64, 62, [188, 0, 188]);
    // Outside the rectangle, and outside the rounded corners, the background.
    for (x, y) in [(20, 44), (108, 44), (64, 20), (64, 66), (25, 73), (62, 110)] {
        assert_pixel(&pixels, x, y, [255; 3]);
    }
    // Only the first eight stops are kept: the green ninth and tenth never
    // reach the ramp, which ends in the blue of the eighth.
    let mut many = vec![stop(0.0, RED)];
    many.extend((1..8).map(|index| stop(index as f32 / 9.0, BLUE)));
    many.push(stop(8.0 / 9.0, Color::rgb(0, 255, 0)));
    many.push(stop(1.0, Color::rgb(0, 255, 0)));
    let pixels = gpu.render(
        1.0,
        &[Primitive::Gradient {
            rect: band,
            radius: 0.0,
            from: point(0.0, 0.0),
            to: point(1.0, 0.0),
            stops: many,
            radial: false,
        }],
        true,
    );
    for x in [44, 64, 84, 102] {
        assert_pixel(&pixels, x, 44, [0, 0, 255]);
    }
}

/// The CPU renderer keeps the ramp's end inside it, so of stops that sit
/// together at the end the first is what shows past it.
#[test]
#[ignore = "requires a graphics adapter"]
fn past_the_end_of_a_ramp_is_the_colour_at_its_end() {
    let mut gpu = Gpu::new();
    let green = Color::rgb(0, 255, 0);
    let pixels = gpu.render(
        1.0,
        &[Primitive::Gradient {
            rect: rect(24.0, 24.0, 80.0, 40.0),
            radius: 0.0,
            from: point(0.0, 0.0),
            to: point(0.5, 0.0),
            stops: vec![stop(0.0, RED), stop(1.0, green), stop(1.0, BLUE)],
            radial: false,
        }],
        true,
    );
    assert_pixel(&pixels, 90, 44, [0, 255, 0]);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn square_gradients_and_hard_shadows_tile_as_square_quads_do() {
    let mut gpu = Gpu::new();
    let page = quad(rect(0.0, 0.0, 128.0, 128.0), BLUE);
    let ramp = |area| Primitive::Gradient {
        rect: area,
        radius: 0.0,
        from: point(0.0, 0.0),
        to: point(1.0, 0.0),
        stops: vec![stop(0.0, RED), stop(1.0, RED)],
        radial: false,
    };
    let cast = |area, spread, inset| Primitive::Shadow {
        rect: area,
        radius: 0.0,
        color: RED,
        blur: 0.0,
        spread,
        offset: point(0.0, 0.0),
        inset,
    };
    let (left, right) = (rect(10.0, 10.0, 21.0, 41.0), rect(31.0, 10.0, 20.0, 41.0));
    // At 125% the two meet between device pixels.
    for scale in [1.0, 1.25] {
        let quads = [page.clone(), quad(left, RED), quad(right, RED)];
        let quads = gpu.render(scale, &quads, true);
        for (name, piece) in [
            ("gradients", [ramp(left), ramp(right)]),
            ("shadows", [left, right].map(|area| cast(area, 0.0, false))),
            // A spread that eats the shape leaves an inset shadow all of the box,
            // the pixel in the middle of it too.
            ("inset", [left, right].map(|area| cast(area, -40.0, true))),
        ] {
            let pixels = gpu.render(scale, &[&[page.clone()][..], &piece].concat(), true);
            assert!(pixels == quads, "{name} at scale {scale}");
        }
    }
}

/// `from` is the middle and `to` the far corner, both in the rectangle's own
/// units, so the ramp ends where the corner is.
#[test]
#[ignore = "requires a graphics adapter"]
fn radial_gradient_runs_from_its_centre_to_the_far_corner() {
    let mut gpu = Gpu::new();
    let square = rect(24.0, 24.0, 81.0, 81.0);
    let pixels = gpu.render(
        1.0,
        &[Primitive::Gradient {
            rect: square,
            radius: 0.0,
            from: point(0.5, 0.5),
            to: point(1.0, 1.0),
            stops: vec![stop(0.0, RED), stop(1.0, BLUE)],
            radial: true,
        }],
        true,
    );
    // The middle of the rectangle is a pixel centre here, and the first stop.
    assert_pixel(&pixels, 64, 64, [255, 0, 0]);
    let at = |x: usize, y: usize| {
        let u = (x as f32 + 0.5 - square.x) / square.width - 0.5;
        let v = (y as f32 + 0.5 - square.y) / square.height - 0.5;
        u.hypot(v) / 0.5f32.hypot(0.5)
    };
    // Near the far corners the ramp is all but spent, and it is the same in
    // every direction from the middle. Boundary pixels are left to the
    // coverage, which softens them as it does a quad's.
    for (x, y) in [(102, 102), (26, 26), (102, 26), (64, 30), (95, 64)] {
        let at = at(x, y);
        assert!(at > 0.5, "({x}, {y}) is only {at} along the ramp");
        assert_pixel(&pixels, x, y, [srgb(1.0 - at), 0, srgb(at)]);
    }
    assert!(at(102, 102) > 0.93, "the corner is where the ramp ends");
    assert_pixel(&pixels, 20, 20, [255; 3]);
}

fn polygon(points: &[(f32, f32)]) -> Path {
    let mut path = Path::new();
    for (index, (x, y)) in points.iter().enumerate() {
        if index == 0 {
            path.move_to(point(*x, *y));
        } else {
            path.line_to(point(*x, *y));
        }
    }
    path.close();
    path
}

/// A path's gradient is laid over its bounds as a rectangle's is over itself,
/// and mixes light; the even-odd rule leaves a hole the non-zero rule fills;
/// a dash leaves gaps.
#[test]
#[ignore = "requires a graphics adapter"]
fn paths_take_gradients_fill_rules_and_dashes() {
    let mut gpu = Gpu::new();
    let band = rect(24.0, 24.0, 81.0, 40.0);
    let across = polygon(&[(24.0, 24.0), (105.0, 24.0), (105.0, 64.0), (24.0, 64.0)]);
    let mut ring = polygon(&[(24.0, 72.0), (56.0, 72.0), (56.0, 104.0), (24.0, 104.0)]);
    ring.move_to(point(32.0, 80.0))
        .line_to(point(48.0, 80.0))
        .line_to(point(48.0, 96.0))
        .line_to(point(32.0, 96.0))
        .close();
    let mut line = Path::new();
    line.move_to(point(64.0, 88.0)).line_to(point(112.0, 88.0));
    let pixels = gpu.render(
        1.0,
        &[
            Primitive::Path {
                path: across,
                fill: Some(Fill {
                    brush: Brush::Linear {
                        from: point(0.0, 0.0),
                        to: point(1.0, 0.0),
                        stops: vec![stop(0.0, RED), stop(1.0, BLUE)],
                    },
                    rule: FillRule::NonZero,
                }),
                stroke: None,
            },
            Primitive::Path {
                path: ring,
                fill: Some(Fill {
                    rule: FillRule::EvenOdd,
                    ..RED.into()
                }),
                stroke: None,
            },
            Primitive::Path {
                path: line,
                fill: None,
                stroke: Some(Stroke {
                    width: 4.0,
                    color: BLUE,
                    dash: Some(Dash::new([8.0, 8.0])),
                    ..Stroke::default()
                }),
            },
        ],
        true,
    );
    assert_eq!(pixels.len(), SIDE * SIDE * 4);
    assert_eq!(gpu.renderer.stats().gradients, 1);
    for x in [26, 44, 64, 84, 102] {
        let at = (x as f32 + 0.5 - band.x) / band.width;
        assert_pixel(&pixels, x, 44, [srgb(1.0 - at), 0, srgb(at)]);
    }
    // The ramp runs along x alone.
    assert_pixel(&pixels, 64, 26, [188, 0, 188]);
    assert_pixel(&pixels, 64, 62, [188, 0, 188]);
    assert_pixel(&pixels, 20, 44, [255; 3]);
    // Wound the same way as the outer ring, the inner one is a hole.
    assert_pixel(&pixels, 28, 76, [255, 0, 0]);
    assert_pixel(&pixels, 40, 88, [255; 3]);
    // The dashes run 64 to 72, 80 to 88 and so on.
    for (x, ink) in [
        (68, true),
        (76, false),
        (84, true),
        (92, false),
        (100, true),
    ] {
        assert_pixel(&pixels, x, 88, if ink { [0, 0, 255] } else { [255; 3] });
    }
}

/// A ramp with no length is all its last colour, as a path's and a
/// rectangle's alike; a stroke cut into more dashes than the most is solid.
#[test]
#[ignore = "requires a graphics adapter"]
fn a_ramp_with_no_length_is_its_last_colour_and_too_fine_a_dash_is_solid() {
    let mut gpu = Gpu::new();
    let same = point(0.5, 0.5);
    let stops = vec![stop(0.0, RED), stop(1.0, BLUE)];
    let mut square = polygon(&[(24.0, 24.0), (60.0, 24.0), (60.0, 60.0), (24.0, 60.0)]);
    square.close();
    let mut line = Path::new();
    line.move_to(point(24.0, 100.0))
        .line_to(point(120.0, 100.0));
    let pixels = gpu.render(
        1.0,
        &[
            Primitive::Gradient {
                rect: rect(70.0, 24.0, 36.0, 36.0),
                radius: 0.0,
                from: same,
                to: same,
                stops: stops.clone(),
                radial: false,
            },
            Primitive::Path {
                path: square,
                fill: Some(Fill {
                    brush: Brush::Radial {
                        from: same,
                        to: same,
                        stops,
                    },
                    rule: FillRule::NonZero,
                }),
                stroke: None,
            },
            Primitive::Path {
                path: line,
                fill: None,
                stroke: Some(Stroke {
                    width: 4.0,
                    color: BLUE,
                    dash: Some(Dash::new([0.01, 0.01])),
                    ..Stroke::default()
                }),
            },
        ],
        true,
    );
    assert_pixel(&pixels, 80, 40, [0, 0, 255]);
    assert_pixel(&pixels, 40, 40, [0, 0, 255]);
    assert_pixel(&pixels, 60, 100, [0, 0, 255]);
}

/// A shadow darkens around its rectangle, out to the spread and three standard
/// deviations, and no further.
#[test]
#[ignore = "requires a graphics adapter"]
fn shadow_blurs_around_its_rectangle_and_ends_three_deviations_out() {
    let mut gpu = Gpu::new();
    let cast = |offset, spread| Primitive::Shadow {
        rect: rect(44.0, 44.0, 40.0, 40.0),
        radius: 0.0,
        color: Color(0, 0, 0, 255),
        blur: 6.0,
        spread,
        offset,
        inset: false,
    };
    let grey = |pixels: &[u8], x: usize, y: usize| pixels[(y * SIDE + x) * 4];
    let pixels = gpu.render(1.0, &[cast(point(0.0, 0.0), 0.0)], true);
    assert_eq!(gpu.renderer.stats().shadows, 1);
    // Under the rectangle the shadow is whole, and it fades outward.
    assert!(grey(&pixels, 64, 64) < 20, "{}", grey(&pixels, 64, 64));
    let near = grey(&pixels, 64, 86);
    assert!(near > grey(&pixels, 64, 64) && near < 240, "{near}");
    assert!(near < grey(&pixels, 64, 94));
    // And it fades over the deviation of 6, not faster or slower: past the
    // edge of the rectangle (at 84) the blurred edge is the Gaussian's tail,
    // 1 - cdf(d / 6) of the black, blended in linear light and shown in sRGB.
    // That is about 213 at 2.5 px and 239 at 6.5 px; a deviation of 3 gives 231
    // and 252 there, and one of 12, 201 and 219.
    for (y, shown) in [(86, 213), (90, 239)] {
        let got = grey(&pixels, 64, y);
        assert!(got.abs_diff(shown) <= 6, "at {y}: {got}, not about {shown}");
    }
    assert!(grey(&pixels, 64, 94) <= grey(&pixels, 64, 100));
    // Three standard deviations out the Gaussian is spent; nothing is drawn
    // past it, and the corners of the target never hear about it.
    assert_pixel(&pixels, 64, 104, [255; 3]);
    assert_pixel(&pixels, 10, 10, [255; 3]);

    // The spread grows the rectangle before it is blurred, so the shadow
    // reaches that much further and stops there.
    let spread = gpu.render(1.0, &[cast(point(0.0, 0.0), 4.0)], true);
    assert!(grey(&spread, 64, 90) < grey(&pixels, 64, 90));
    assert_pixel(&spread, 64, 108, [255; 3]);

    // The offset moves the whole shadow, and takes it off the left edge.
    let moved = gpu.render(1.0, &[cast(point(16.0, 0.0), 0.0)], true);
    for (x, y) in [(46, 64), (64, 64), (64, 90), (86, 50)] {
        let (there, here) = (grey(&moved, x + 16, y), grey(&pixels, x, y));
        assert!(
            there.abs_diff(here) <= 1,
            "({x}, {y}) is {there}, was {here}"
        );
    }
    assert!(grey(&moved, 42, 64) > grey(&pixels, 42, 64) + 20);

    // The corners follow the radius: rounded to a circle, the rectangle's
    // corner is further from the shadow than the square one's.
    let round = gpu.render(
        1.0,
        &[Primitive::Shadow {
            rect: rect(44.0, 44.0, 40.0, 40.0),
            radius: 20.0,
            color: Color(0, 0, 0, 255),
            blur: 6.0,
            spread: 0.0,
            offset: point(0.0, 0.0),
            inset: false,
        }],
        true,
    );
    // The corner pixel is 184 for the square shadow and 226 for the round one.
    assert!(grey(&round, 47, 47) > grey(&pixels, 47, 47) + 30);
    assert!(grey(&round, 64, 64) < 20, "{}", grey(&round, 64, 64));
}

/// On a dark page a shadow has a dozen levels to fade through. The steps between
/// them are dithered: no level fills a band of its own, and the fade itself is
/// as even as it was.
#[test]
#[ignore = "requires a graphics adapter"]
fn slow_fades_on_a_dark_page_have_no_bands() {
    let mut gpu = Gpu::new();
    let page = Primitive::Quad {
        rect: rect(0.0, 0.0, 128.0, 128.0),
        color: Color::rgb(27, 27, 27),
        radius: 0.0,
    };
    let shadow = Primitive::Shadow {
        rect: rect(-100.0, -100.0, 120.0, 400.0),
        radius: 0.0,
        color: Color(0, 0, 0, 140),
        blur: 32.0,
        spread: 0.0,
        offset: point(0.0, 0.0),
        inset: false,
    };
    let ramp = Primitive::Gradient {
        rect: rect(0.0, 0.0, 128.0, 128.0),
        radius: 0.0,
        from: point(0.0, 0.0),
        to: point(1.0, 0.0),
        stops: vec![stop(0.0, Color(0, 0, 0, 140)), stop(1.0, Color(0, 0, 0, 0))],
        radial: false,
    };
    for (what, fade) in [("shadow", shadow), ("gradient", ramp)] {
        let pixels = gpu.render(1.0, &[page.clone(), fade], true);
        let shown = &pixels;
        let column = |x: usize| (16..112).map(move |y| shown[(y * SIDE + x) * 4]);
        // The part of the fade that is neither whole nor spent.
        let mean = |x: usize| column(x).map(f32::from).sum::<f32>() / 96.0;
        let fading = (0..128)
            .filter(|&x| mean(x) > 20.0 && mean(x) < 26.4)
            .collect::<Vec<_>>();
        assert!(fading.len() > 30, "{what}: {}", fading.len());
        let flat = |x: usize| column(x).min() == column(x).max();
        let widest = fading
            .chunk_by(|&left, &right| flat(left) == flat(right))
            .filter(|run| flat(run[0]))
            .map(<[usize]>::len)
            .max()
            .unwrap_or(0);
        assert!(widest <= 2, "{what}: a band {widest} px wide");
        for pair in fading.windows(2) {
            let (left, right) = (mean(pair[0]), mean(pair[1]));
            assert!(right > left - 0.2, "{what} at {}: {left} {right}", pair[0]);
        }
        for &x in &fading {
            let (low, high) = (column(x).min().unwrap(), column(x).max().unwrap());
            assert!(high - low <= 2, "{what} at {x}: {low} to {high}");
        }
    }
}

/// An inset shadow is the same blur inverted: the inside edge darkens, the
/// middle stays clear and nothing leaves the rectangle.
#[test]
#[ignore = "requires a graphics adapter"]
fn inset_shadow_darkens_the_inside_edge_and_leaves_the_middle() {
    let mut gpu = Gpu::new();
    let pixels = gpu.render(
        1.0,
        &[Primitive::Shadow {
            rect: rect(24.0, 24.0, 80.0, 80.0),
            radius: 0.0,
            color: Color(0, 0, 0, 255),
            blur: 6.0,
            spread: 0.0,
            offset: point(0.0, 0.0),
            inset: true,
        }],
        true,
    );
    let grey = |x: usize, y: usize| pixels[(y * SIDE + x) * 4];
    assert_pixel(&pixels, 64, 64, [255; 3]);
    for (x, y) in [(25, 64), (102, 64), (64, 25), (64, 102)] {
        assert!(grey(x, y) < 215, "({x}, {y}) is {}", grey(x, y));
    }
    assert!(grey(25, 64) < grey(31, 64) && grey(31, 64) < grey(64, 64));
    // Outside the rectangle an inset shadow draws nothing at all.
    for (x, y) in [(20, 64), (108, 64), (64, 20), (64, 108)] {
        assert_pixel(&pixels, x, y, [255; 3]);
    }
}

/// A pipeline of the test's own, as an application's custom draw would have:
/// one triangle over the whole clip space in solid green, which the renderer's
/// scissor cuts down to the primitive's rectangle.
fn solid_pipeline(device: &wgpu::Device) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("custom draw"),
        source: wgpu::ShaderSource::Wgsl(
            "@vertex
             fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
                 let x = f32(i32(index) / 2) * 4.0 - 1.0;
                 let y = f32(i32(index) % 2) * 4.0 - 1.0;
                 return vec4<f32>(x, y, 0.0, 1.0);
             }
             @fragment
             fn fs_main() -> @location(0) vec4<f32> {
                 return vec4<f32>(0.0, 1.0, 0.0, 1.0);
             }"
            .into(),
        ),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("custom draw"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::TextureFormat::Rgba8UnormSrgb.into())],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

#[test]
#[ignore = "requires a graphics adapter"]
fn custom_draws_where_it_is_told_and_an_unknown_id_draws_nothing() {
    let mut gpu = Gpu::new();
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let calls = std::sync::Arc::clone(&seen);
    let mut pipeline = None;
    gpu.renderer.set_custom_draw(
        7,
        Some(Box::new(move |draw: CustomDraw<'_>| {
            calls
                .lock()
                .unwrap()
                .push((draw.rect, draw.scale, draw.target_size));
            let pipeline = pipeline.get_or_insert_with(|| solid_pipeline(draw.device));
            draw.pass.set_pipeline(pipeline);
            draw.pass.draw(0..3, 0..1);
        })),
    );
    let mine = rect(32.0, 40.0, 48.0, 24.0);
    let scene = [
        quad(rect(0.0, 0.0, 128.0, 128.0), RED),
        Primitive::Custom { rect: mine, id: 7 },
        Primitive::Custom {
            rect: rect(0.0, 100.0, 40.0, 20.0),
            id: 99,
        },
        quad(rect(64.0, 40.0, 16.0, 24.0), BLUE),
    ];
    let pixels = gpu.render(1.0, &scene, true);
    let (green, red, blue) = ([0, 255, 0], [255, 0, 0], [0, 0, 255]);
    for (x, y) in [(33, 41), (63, 62)] {
        assert_pixel(&pixels, x, y, green);
    }
    // The quad after it still covers it: a custom draw keeps its place in the
    // display list.
    assert_pixel(&pixels, 70, 45, blue);
    assert_pixel(&pixels, 76, 55, blue);
    // The unknown id draws nothing, and nothing else moved.
    for (x, y) in [(10, 105), (30, 110), (31, 41), (33, 39), (10, 10)] {
        assert_pixel(&pixels, x, y, red);
    }

    // The callback is told the scale, and the scissor follows it.
    let pixels = gpu.render(2.0, &scene, true);
    assert_pixel(&pixels, 70, 82, green);
    assert_pixel(&pixels, 62, 82, red);
    assert_eq!(
        *seen.lock().unwrap(),
        vec![(mine, 1.0, [128, 128]), (mine, 2.0, [128, 128])]
    );

    // Forgotten, the id draws nothing and the callback is not called again.
    gpu.renderer.set_custom_draw(7, None);
    let pixels = gpu.render(1.0, &scene, true);
    assert_pixel(&pixels, 33, 41, red);
    assert_pixel(&pixels, 70, 45, blue);
    assert_eq!(seen.lock().unwrap().len(), 2);
}

/// Glyphs stay reserved until the atlas is trimmed, and a frame that fails
/// draws nothing to trim after.
#[test]
#[ignore = "requires a graphics adapter"]
fn a_frame_after_one_that_filled_the_glyph_atlas_draws_its_text() {
    // An atlas this small holds a handful of large glyphs.
    let limits = wgpu::Limits {
        max_texture_dimension_2d: 256,
        ..wgpu::Limits::default()
    };
    let mut gpu = Gpu::request(wgpu::Features::empty(), limits);
    let letter = |letter: char, font_size| Primitive::Text {
        rect: rect(0.0, 0.0, 128.0, 128.0),
        text: letter.to_string(),
        font_size,
        color: Color(0, 0, 0, 255),
    };
    let scene = Scene {
        size: Size::new(128.0, 128.0),
        primitives: ('A'..='Z').map(|c| letter(c, 100.0)).collect(),
    };
    let view = gpu
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    let size = [SIDE as u32; 2];
    let filled = gpu.renderer.render(
        &gpu.device,
        &gpu.queue,
        &view,
        size,
        1.0,
        &scene,
        Color::WHITE,
    );
    assert!(filled.is_err(), "the atlas holds every letter");
    // Fails inside `render` while the letters of the last frame are reserved.
    let pixels = gpu.render(1.0, &[letter('a', 90.0)], true);
    assert!(pixels.chunks(4).any(|pixel| pixel[0] < 64), "no ink");
}

/// A callback is not part of what damage tracks, so registering one redraws
/// the next frame whole.
#[test]
#[ignore = "requires a graphics adapter"]
fn a_custom_draw_registered_later_shows_outside_the_damage() {
    let mut gpu = Gpu::new();
    let scene = [
        quad(rect(0.0, 0.0, 128.0, 128.0), RED),
        Primitive::Custom {
            rect: rect(32.0, 40.0, 48.0, 24.0),
            id: 7,
        },
    ];
    let corner = [rect(0.0, 0.0, 4.0, 4.0)];
    gpu.damaged(1.0, &scene, true, &corner);
    let mut pipeline = None;
    gpu.renderer.set_custom_draw(
        7,
        Some(Box::new(move |draw: CustomDraw<'_>| {
            let pipeline = pipeline.get_or_insert_with(|| solid_pipeline(draw.device));
            draw.pass.set_pipeline(pipeline);
            draw.pass.draw(0..3, 0..1);
        })),
    );
    let pixels = gpu.damaged(1.0, &scene, false, &corner);
    assert_pixel(&pixels, 40, 50, [0, 255, 0]);
    // Forgotten again, what it drew does not stay on the canvas.
    gpu.renderer.set_custom_draw(7, None);
    let pixels = gpu.damaged(1.0, &scene, false, &corner);
    assert_pixel(&pixels, 40, 50, [255, 0, 0]);
}

/// A damaged rectangle is cleared before it is drawn again. Without that,
/// whatever it held stays under the new frame, and anything that was there
/// and is gone, a popup above all, shows through it.
#[test]
#[ignore = "requires a graphics adapter"]
fn what_a_damaged_rectangle_held_is_gone_when_nothing_replaces_it() {
    let mut gpu = Gpu::new();
    let page = quad(rect(0.0, 0.0, 128.0, 128.0), BLUE);
    let popup = quad(rect(20.0, 20.0, 60.0, 40.0), RED);
    let over = rect(20.0, 20.0, 60.0, 40.0);

    // The first frame establishes the canvas: a page with a popup over it.
    gpu.damaged(1.0, &[page.clone(), popup.clone()], true, &[]);
    let with_popup = gpu.damaged(1.0, &[page.clone(), popup], true, &[over]);
    assert_pixel(&with_popup, 40, 30, [255, 0, 0]);

    // The popup goes, and the only news is the rectangle it was in.
    let without = gpu.damaged(1.0, std::slice::from_ref(&page), true, &[over]);
    assert_pixel(&without, 40, 30, [0, 0, 255]);
    assert_pixel(&without, 100, 100, [0, 0, 255]);

    // The same where nothing at all is drawn in the damaged rectangle: what
    // is left has to be the clear colour, not the last frame.
    let bare = gpu.damaged(
        1.0,
        &[quad(rect(0.0, 90.0, 128.0, 38.0), BLUE)],
        true,
        &[over],
    );
    assert_pixel(&bare, 40, 30, [255; 3]);
    assert_pixel(&bare, 40, 100, [0, 0, 255]);
}

/// How much of each device pixel `inside` takes as inside, sampled on a
/// 16 by 16 grid: the exact coverage the CPU renderer draws, near enough.
fn exact_coverage(scale: f32, inside: &dyn Fn(Point) -> bool) -> Vec<f32> {
    const GRID: usize = 16;
    let mut coverage = Vec::with_capacity(SIDE * SIDE);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let mut hits = 0;
            for sy in 0..GRID {
                for sx in 0..GRID {
                    let at = point(
                        (x as f32 + (sx as f32 + 0.5) / GRID as f32) / scale,
                        (y as f32 + (sy as f32 + 0.5) / GRID as f32) / scale,
                    );
                    hits += usize::from(inside(at));
                }
            }
            coverage.push(hits as f32 / (GRID * GRID) as f32);
        }
    }
    coverage
}

/// Fills `path` black on white at `scale` and checks it against the exact
/// coverage of the shape `inside` describes: every pixel the outline
/// passes through is a shade between, as it is on the CPU, and none is far
/// from what the CPU draws there.
#[track_caller]
fn assert_fill_is_anti_aliased(
    gpu: &mut Gpu,
    scale: f32,
    path: Path,
    rule: FillRule,
    inside: &dyn Fn(Point) -> bool,
) {
    let pixels = gpu.render(
        scale,
        &[Primitive::Path {
            path,
            fill: Some(Fill {
                rule,
                ..Color::rgb(0, 0, 0).into()
            }),
            stroke: None,
        }],
        true,
    );
    let exact = exact_coverage(scale, inside);
    let linear = |value: u8| {
        let value = f32::from(value) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    let (mut edge, mut shaded, mut total) = (0, 0, 0.0);
    for (at, exact) in exact.iter().enumerate() {
        let drawn = 1.0 - linear(pixels[at * 4]);
        let off = (drawn - exact).abs();
        // Where edges cross, their fringes overlap; measured up to 0.57.
        assert!(
            off < 0.65,
            "{rule:?} at {scale}x: pixel ({}, {}) covered {drawn:.2}, exactly {exact:.2}",
            at % SIDE,
            at / SIDE
        );
        if (0.1..=0.9).contains(exact) {
            edge += 1;
            total += off;
            shaded += usize::from((0.03..=0.97).contains(&drawn));
        }
    }
    assert!(edge > 0, "the shape has no outline in view");
    let mean = total / edge as f32;
    assert!(
        shaded * 100 >= edge * 95,
        "{rule:?} at {scale}x: {shaded} of {edge} outline pixels are shaded"
    );
    // A flattened curve runs a little inside the curve, so a circle's
    // outline pixels are drawn a shade lighter than exactly; measured on
    // Direct3D 12: at most 0.11 on a circle, 0.04 on straight edges.
    assert!(
        mean < 0.15,
        "{rule:?} at {scale}x: mean difference {mean:.3}"
    );
}

/// The fill of a circle, a rounded rectangle and a pentagram whose edges
/// cross, by either rule, shades the pixels along its outline as the CPU
/// renderer does, whatever the adapter's multisampling.
#[test]
#[ignore = "requires a graphics adapter"]
fn filled_paths_are_anti_aliased_like_the_cpu_draws_them() {
    // How far along the tangent a cubic's handles reach to draw a quarter circle.
    const HANDLE: f32 = 0.552_284_8;
    let mut gpu = Gpu::new();
    for scale in [1.0, 1.5] {
        let (cx, cy, r) = (40.0, 40.0, 30.3);
        let mut circle = Path::new();
        circle.move_to(point(cx + r, cy));
        for quarter in 0..4 {
            let angle = |turns: f32| std::f32::consts::FRAC_PI_2 * turns;
            let (from, to) = (angle(quarter as f32), angle(quarter as f32 + 1.0));
            let on = |angle: f32| point(cx + r * angle.cos(), cy + r * angle.sin());
            let (a, b) = (on(from), on(to));
            circle.cubic_to(
                point(a.x - HANDLE * r * from.sin(), a.y + HANDLE * r * from.cos()),
                point(b.x + HANDLE * r * to.sin(), b.y - HANDLE * r * to.cos()),
                b,
            );
        }
        circle.close();
        assert_fill_is_anti_aliased(&mut gpu, scale, circle, FillRule::NonZero, &|at| {
            (at.x - cx).hypot(at.y - cy) < r
        });

        // A rectangle 8.3 units from each side, its corners rounded 12.
        let (low, high, radius) = (8.3, 75.7, 12.0);
        let mut rounded = Path::new();
        rounded
            .move_to(point(low + radius, low))
            .line_to(point(high - radius, low))
            .cubic_to(
                point(high - radius * (1.0 - HANDLE), low),
                point(high, low + radius * (1.0 - HANDLE)),
                point(high, low + radius),
            )
            .line_to(point(high, high - radius))
            .cubic_to(
                point(high, high - radius * (1.0 - HANDLE)),
                point(high - radius * (1.0 - HANDLE), high),
                point(high - radius, high),
            )
            .line_to(point(low + radius, high))
            .cubic_to(
                point(low + radius * (1.0 - HANDLE), high),
                point(low, high - radius * (1.0 - HANDLE)),
                point(low, high - radius),
            )
            .line_to(point(low, low + radius))
            .cubic_to(
                point(low, low + radius * (1.0 - HANDLE)),
                point(low + radius * (1.0 - HANDLE), low),
                point(low + radius, low),
            )
            .close();
        assert_fill_is_anti_aliased(&mut gpu, scale, rounded, FillRule::NonZero, &|at| {
            let dx = (low + radius - at.x).max(at.x - (high - radius)).max(0.0);
            let dy = (low + radius - at.y).max(at.y - (high - radius)).max(0.0);
            (low..high).contains(&at.x) && (low..high).contains(&at.y) && dx.hypot(dy) < radius
        });

        let tips: Vec<Point> = (0..5)
            .map(|index| {
                let angle = std::f32::consts::PI * 0.8 * index as f32;
                point(42.0 + 36.0 * angle.sin(), 44.0 - 36.0 * angle.cos())
            })
            .collect();
        let star = polygon(&tips.iter().map(|at| (at.x, at.y)).collect::<Vec<_>>());
        let winding = |at: Point| {
            let mut winding = 0;
            for (index, a) in tips.iter().enumerate() {
                let b = tips[(index + 1) % tips.len()];
                let side = (b.x - a.x) * (at.y - a.y) - (at.x - a.x) * (b.y - a.y);
                if a.y <= at.y && b.y > at.y && side > 0.0 {
                    winding += 1;
                } else if a.y > at.y && b.y <= at.y && side < 0.0 {
                    winding -= 1;
                }
            }
            winding
        };
        assert_fill_is_anti_aliased(&mut gpu, scale, star.clone(), FillRule::NonZero, &|at| {
            winding(at) != 0
        });
        assert_fill_is_anti_aliased(&mut gpu, scale, star, FillRule::EvenOdd, &|at| {
            winding(at) % 2 != 0
        });
    }
}

fn rounded(rect: Rect, color: Color, corners: Corners) -> Primitive {
    Primitive::RoundedQuad {
        rect,
        color,
        corners,
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn a_rounded_quad_is_round_only_at_the_corners_that_have_a_radius() {
    let mut gpu = Gpu::new();
    // A header, round on top and square below, with a square body under it:
    // at 125% the two meet between device pixels.
    let page = [
        rounded(rect(10.0, 10.0, 60.0, 21.0), RED, Corners::top(10.0)),
        quad(rect(10.0, 31.0, 60.0, 21.0), RED),
    ];
    for scale in [1.0, 1.25] {
        let pixels = gpu.render(scale, &page, true);
        let at = |x: f32, y: f32| ((x * scale) as usize, (y * scale) as usize);
        for (x, y) in [(10.5, 10.5), (69.0, 10.5)] {
            let (x, y) = at(x, y);
            assert_pixel(&pixels, x, y, [255; 3]);
        }
        // A pixel in from the edge, which a feathered edge leaves whole.
        for (x, y) in [(11.5, 29.5), (68.5, 29.5), (40.0, 20.0)] {
            let (x, y) = at(x, y);
            assert_pixel(&pixels, x, y, [255, 0, 0]);
        }
        // No seam where the header's square edge meets the body.
        let (x, _) = at(40.0, 0.0);
        for y in (31.0 * scale) as usize - 1..=(31.0 * scale) as usize + 1 {
            assert_pixel(&pixels, x, y, [255, 0, 0]);
        }
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn the_side_of_a_header_is_as_soft_above_the_square_corner_as_it_is_beside_the_round_one() {
    let mut gpu = Gpu::new();
    // A side with a round corner at one end and a square one at the other is
    // softened along all of it, as a quad's is: no step where the corners meet.
    let header = [rounded(
        rect(10.25, 10.0, 60.0, 80.0),
        RED,
        Corners::top(10.0),
    )];
    for scale in [1.0, 1.25] {
        let pixels = gpu.render(scale, &header, true);
        let at = |y: f32| ((10.25 * scale) as usize, (y * scale) as usize);
        let (x, upper) = at(35.0);
        let (_, lower) = at(65.0);
        let pixel = |y: usize| &pixels[(y * SIDE + x) * 4..][..3];
        assert_eq!(pixel(upper), pixel(lower), "scale {scale}");
        // And the bottom edge, square at both ends, is whole.
        let (x, bottom) = at(89.5);
        assert_pixel(&pixels, x + 8, bottom, [255, 0, 0]);
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn corners_of_different_kinds_leave_no_seam_where_they_meet() {
    let mut gpu = Gpu::new();
    for corners in [
        Corners::top(10.0),
        Corners::bottom(10.0),
        Corners::new(10.0, 0.0, 0.0, 10.0),
        Corners::new(0.0, 10.0, 10.0, 0.0),
        Corners::new(10.0, 0.0, 0.0, 0.0),
    ] {
        // The middle falls inside a block of two by two pixels, whose
        // differences the edges are softened by, for some of the sizes only.
        // Two round corners beside each other show it in a long box alone.
        for (width, height) in [(60, 61), (61, 62), (62, 63), (63, 64), (100, 22), (22, 100)] {
            let area = rect(10.0, 10.0, width as f32, height as f32);
            let pixels = gpu.render(1.0, &[rounded(area, RED, corners)], true);
            for y in 11..height + 9 {
                for x in 11..width + 9 {
                    let in_corner = (x < 21 || x >= width - 1) && (y < 21 || y >= height - 1);
                    if !in_corner {
                        assert_pixel(&pixels, x, y, [255, 0, 0]);
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn a_square_corner_between_two_soft_sides_is_as_soft_as_they_are() {
    let mut gpu = Gpu::new();
    let page = quad(rect(0.0, 0.0, 128.0, 128.0), BLUE);
    let corners = Corners::new(8.0, 0.0, 16.0, 0.0);
    // The corner falls on each place in a block of two by two pixels, whose
    // differences are not the same on every driver.
    for (x, y) in [(10, 10), (11, 10), (10, 11), (11, 11)] {
        let area = rect(x as f32, y as f32, 60.0, 40.0);
        let pixels = gpu.render(1.0, &[page.clone(), rounded(area, RED, corners)], true);
        let pixel = |x: usize, y: usize| &pixels[(y * SIDE + x) * 4..][..3];
        let side = pixel(x + 40, y);
        assert_eq!(pixel(x + 59, y), side, "top right, box at ({x}, {y})");
        assert_eq!(pixel(x, y + 39), side, "bottom left, box at ({x}, {y})");
        // A pixel in from both sides is whole.
        assert_pixel(&pixels, x + 58, y + 1, [255, 0, 0]);
        assert_pixel(&pixels, x + 1, y + 38, [255, 0, 0]);
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn four_equal_corners_are_drawn_as_a_quad_of_that_radius_is() {
    let mut gpu = Gpu::new();
    for scale in [1.0, 1.25, 2.0] {
        for radius in [0.0, 6.0, 40.0] {
            let area = rect(10.25, 10.5, 50.5, 40.25);
            let plain = gpu.render(
                scale,
                &[Primitive::Quad {
                    rect: area,
                    color: RED,
                    radius,
                }],
                true,
            );
            let corners = gpu.render(scale, &[rounded(area, RED, Corners::all(radius))], true);
            assert!(plain == corners, "radius {radius} at scale {scale}");
        }
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn rounded_quads_share_a_draw_list_with_quads_and_replay_from_the_cache() {
    let mut gpu = Gpu::new();
    let page = [
        quad(rect(0.0, 0.0, 128.0, 128.0), BLUE),
        rounded(
            rect(10.0, 10.0, 60.0, 40.0),
            RED,
            Corners::new(8.0, 0.0, 16.0, 0.0),
        ),
        quad(rect(80.0, 80.0, 30.0, 30.0), RED),
        rounded(rect(10.0, 70.0, 40.0, 40.0), RED, Corners::bottom(12.0)),
    ];
    let first = gpu.render(1.0, &page, true);
    let again = gpu.render(1.0, &page, false);
    assert!(first == again, "a replay draws the same picture");
    assert_eq!(
        gpu.renderer.stats().quads,
        4,
        "a rounded quad is a quad draw"
    );
    // The square corner is red, but for the softness of the sides it is
    // between; the round one lets the blue page through.
    assert_pixel(&first, 10, 10, [0, 0, 255]);
    assert_pixel(&first, 68, 11, [255, 0, 0]);
    assert_pixel(&first, 10, 109, [0, 0, 255]);
}
