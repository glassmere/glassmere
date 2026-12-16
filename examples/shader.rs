//! A viewport the application draws itself: ordinary controls beside a
//! rectangle painted by a WGSL fragment shader.
//!
//! The window is built from stock widgets: a switch plays and pauses the
//! animation, sliders set the zoom, the warp and the hue that the shader
//! reads from a uniform buffer, and Restart sets the clock back to zero. The
//! rectangle is a `Ui::gpu_view`: a hole in the scene that the GPU renderer
//! fills by calling what `AppOptions::gpu` registered with
//! `Renderer::set_custom_draw`. That callback gets the device, the
//! queue and the render pass of the window, so it draws with wgpu itself: it
//! sets the viewport to the hole, writes the uniforms and draws a triangle
//! with `shader.wgsl`.
//!
//! A window starts on the CPU renderer and, this application having drawing of
//! its own, asks for the GPU at its first frame with the hole in it
//! (`GraphicsBackend::Adaptive`). On the CPU renderer, which is also what the
//! window falls back to when there is no graphics adapter (or
//! `GLASSMERE_RENDERER=cpu` asks for it), the hole is empty and nothing of
//! this runs. The widget draws a labelled placeholder
//! behind the hole, so the window still says what is missing. The side panel
//! says which of the two is painting, by whether the callback has run.
//!
//! The callback is told the format of what it draws into (`CustomDraw::format`),
//! which the pipeline's colour target has to match, so nothing here guesses it.
//!
//! Run it with `cargo run -p glassmere-examples --example shader`; add
//! `--smoke` to draw three frames and exit.
#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use glassmere::UiWidgets;
use glassmere::render::wgpu;
use glassmere::render::{CustomDraw, Renderer};
use glassmere::{
    Align, App, AppOptions, Button, Color, Effects, GpuSetup, GpuView, Label, Length, Primitive,
    Rect, Size, Style, TextWrap, Ui, run,
};
use std::cell::Cell;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The id of the hole: what `Primitive::Custom` carries and what
/// `set_custom_draw` is registered under.
const VIEWPORT: u64 = 1;

/// The shader, compiled into the executable.
const SHADER: &str = include_str!("shader.wgsl");

/// What the shader reads: two `vec4`s, in the order `Params` in `shader.wgsl`
/// has them.
const PARAMS_BYTES: usize = 32;

/// What the sliders set.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    zoom: f32,
    warp: f32,
    /// In degrees.
    hue: f32,
}

/// What the window and the draw callback share: the callback runs on the
/// renderer's side of the window and reads it when it draws, so that the
/// uniforms of a frame are the ones of that frame and not of the last time
/// the view was declared.
struct Shared {
    playing: bool,
    look: Look,
    /// The time that ran before the animation was last resumed.
    banked: Duration,
    /// When it was last resumed, while it is playing.
    resumed: Option<Instant>,
    /// How many times the callback has drawn. It stays zero on the CPU
    /// renderer, which never calls it.
    draws: u64,
}

impl Shared {
    fn new() -> Self {
        Self {
            playing: true,
            look: Look {
                zoom: 1.6,
                warp: 0.8,
                hue: 200.0,
            },
            banked: Duration::ZERO,
            resumed: Some(Instant::now()),
            draws: 0,
        }
    }

    /// Seconds of animation so far; a paused animation stands still.
    fn time(&self) -> f32 {
        let running = self.resumed.map_or(Duration::ZERO, |at| at.elapsed());
        (self.banked + running).as_secs_f32()
    }

    fn set_playing(&mut self, playing: bool) {
        if playing == self.playing {
            return;
        }
        if playing {
            self.resumed = Some(Instant::now());
        } else if let Some(at) = self.resumed.take() {
            self.banked += at.elapsed();
        }
        self.playing = playing;
    }

    fn restart(&mut self) {
        self.banked = Duration::ZERO;
        self.resumed = self.playing.then(Instant::now);
    }

    /// The bytes of the uniform buffer for a rectangle of `aspect`.
    fn params(&self, aspect: f32) -> [u8; PARAMS_BYTES] {
        pack([
            self.time(),
            aspect,
            self.look.zoom,
            self.look.warp,
            self.look.hue.to_radians(),
            0.0,
            0.0,
            0.0,
        ])
    }
}

/// Eight `f32`s as the bytes the GPU reads.
fn pack(values: [f32; 8]) -> [u8; PARAMS_BYTES] {
    let mut bytes = [0; PARAMS_BYTES];
    for (at, value) in values.iter().enumerate() {
        bytes[at * 4..at * 4 + 4].copy_from_slice(&value.to_ne_bytes());
    }
    bytes
}

type Controls = Arc<Mutex<Shared>>;

/// A panic in one thread must not stop the other from drawing.
fn lock(controls: &Controls) -> MutexGuard<'_, Shared> {
    controls.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the callback builds the first time it is called, when it has a
/// device to build it on.
struct Drawing {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl Drawing {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shader example"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shader example"),
            // The layout is taken from what the shader declares.
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(format.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shader example uniforms"),
            size: PARAMS_BYTES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shader example uniforms"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        Self {
            pipeline,
            uniforms,
            bind_group,
        }
    }

    /// Draws into the hole the renderer is at. The pass is scissored to it
    /// already; the viewport makes the triangle's clip space the hole, so
    /// that the shader's `uv` runs across it whatever the window's size.
    fn draw(&self, frame: CustomDraw<'_>, controls: &Controls) {
        let rect = frame.rect;
        let params = {
            let mut shared = lock(controls);
            shared.draws += 1;
            shared.params(rect.width / rect.height.max(1.0))
        };
        // Takes effect before the commands of the frame run.
        frame.queue.write_buffer(&self.uniforms, 0, &params);
        let scale = frame.scale;
        frame.pass.set_viewport(
            rect.x * scale,
            rect.y * scale,
            rect.width * scale,
            rect.height * scale,
            0.0,
            1.0,
        );
        frame.pass.set_pipeline(&self.pipeline);
        frame.pass.set_bind_group(0, &self.bind_group, &[]);
        frame.pass.draw(0..3, 0..1);
        // The renderer sets the viewport back to the whole surface itself.
    }
}

/// What `AppOptions::gpu` runs once the window's renderer exists: registers
/// the drawing for the hole. The callback itself is created lazily, since the
/// device is not at hand here but is in each call.
fn gpu_setup(controls: Controls) -> GpuSetup {
    GpuSetup::new(move |renderer: &mut Renderer| {
        let controls = controls.clone();
        let mut drawing: Option<Drawing> = None;
        renderer.set_custom_draw(
            VIEWPORT,
            Some(Box::new(move |frame| {
                drawing
                    .get_or_insert_with(|| Drawing::new(frame.device, frame.format))
                    .draw(frame, &controls);
            })),
        );
    })
}

/// The viewport's scene: a placeholder, then the hole over it. Where there is
/// a GPU the hole covers the placeholder completely; where there is none the
/// placeholder is what shows.
///
/// A scene that does not change gives the renderer no damage, and so no
/// reason to call the shader again. The placeholder is also what changes
/// under the hole: its colour moves by a shade with each declaration (`tick`),
/// which damages the whole viewport and so makes the renderer draw all of it
/// again. On the CPU renderer that is a shade nobody can see.
fn placeholder(size: Size, time: f32, tick: u32) -> Vec<Primitive> {
    let whole = Rect {
        x: 0.0,
        y: 0.0,
        width: size.width,
        height: size.height,
    };
    let line = |y: f32, height: f32| Rect {
        x: 24.0,
        y: size.height / 2.0 + y,
        width: (size.width - 48.0).max(0.0),
        height,
    };
    vec![
        Primitive::Quad {
            rect: whole,
            color: Color::rgb(18, 24, 38 + (tick % 4) as u8),
            radius: 0.0,
        },
        Primitive::Text {
            rect: line(-64.0, 30.0),
            text: "Shader viewport".into(),
            font_size: 22.0,
            color: Color::rgb(226, 232, 240),
        },
    ]
    .into_iter()
    // Short lines, since a text primitive does not wrap and the viewport can
    // be as narrow as its minimum.
    .chain(
        [
            "The CPU renderer paints",
            "this window, so the shader",
            "has nothing to draw into.",
            "It needs a GPU adapter.",
        ]
        .into_iter()
        .enumerate()
        .map(|(index, text)| Primitive::Text {
            rect: line(-24.0 + 22.0 * index as f32, 22.0),
            text: text.into(),
            font_size: 14.0,
            color: Color::rgb(148, 163, 184),
        }),
    )
    .chain([Primitive::Text {
        rect: line(72.0, 22.0),
        text: format!("t = {time:.1} s"),
        font_size: 14.0,
        color: Color::rgb(100, 116, 139),
    }])
    .collect()
}

#[derive(Clone, Debug)]
enum Msg {
    Playing(bool),
    Zoom(f64),
    Warp(f64),
    Hue(f64),
    Restart,
}

struct ShaderDemo {
    controls: Controls,
    /// How many times the view has been declared, which `viewport` turns into
    /// the shade that keeps the whole viewport damaged.
    declarations: Cell<u32>,
}

impl App for ShaderDemo {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        let mut shared = lock(&self.controls);
        match message {
            Msg::Playing(on) => shared.set_playing(on),
            Msg::Zoom(zoom) => shared.look.zoom = zoom as f32,
            Msg::Warp(warp) => shared.look.warp = warp as f32,
            Msg::Hue(hue) => shared.look.hue = hue as f32,
            Msg::Restart => shared.restart(),
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let tick = self.declarations.get().wrapping_add(1);
        self.declarations.set(tick);
        let (playing, look, time, draws) = {
            let shared = lock(&self.controls);
            (shared.playing, shared.look, shared.time(), shared.draws)
        };
        // The clock moves without a message, so while it runs the view asks
        // for the next frame itself.
        if playing {
            ui.request_redraw();
        }
        let theme = ui.theme().clone();
        let muted = Style::default()
            .font_size(13.0)
            .foreground(theme.text_muted)
            .wrap(TextWrap::Word)
            .width(Length::Percent(1.0));
        let page = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(20.0)
            .gap(20.0);
        // A scroll view, so that a window too small for the controls and the
        // viewport can reach both: the viewport wraps under the controls, at
        // a height of its own, and fills the window's when there is room.
        ui.scroll(page, |ui| {
            let row = Style::default()
                .width(Length::Percent(1.0))
                .min_height(Length::Percent(1.0))
                .gap(20.0)
                .wrap_items(true)
                .align_items(Align::Stretch);
            ui.row(row, |ui| {
                ui.column(
                    Style::default()
                        .width(Length::Px(300.0))
                        .max_width(Length::Percent(1.0))
                        .gap(14.0),
                    |ui| {
                        ui.label(Label::new("Shader").style(Style::default().font_size(26.0)));
                        ui.label(
                            Label::new(
                                "The picture on the right is drawn by a WGSL fragment shader \
                             inside the window's own render pass. The controls are \
                             ordinary widgets, and what they set reaches the shader as \
                             a uniform.",
                            )
                            .style(muted.clone()),
                        );
                        ui.switch("Playing", playing, Msg::Playing);
                        ui.slider("Zoom", f64::from(look.zoom), 0.5..=4.0, 0.05, Msg::Zoom);
                        ui.slider("Warp", f64::from(look.warp), 0.0..=2.0, 0.05, Msg::Warp);
                        ui.slider("Hue", f64::from(look.hue), 0.0..=360.0, 1.0, Msg::Hue);
                        ui.row(Style::default().gap(10.0), |ui| {
                            ui.button(Button::new("Restart").on_click(Msg::Restart));
                        });
                        ui.label(Label::new(format!("t = {time:.2} s")));
                        let status = if draws > 0 {
                            let times = if draws == 1 { "time" } else { "times" };
                            format!("GPU renderer: the shader has drawn {draws} {times}.")
                        } else {
                            String::from(
                                "The shader has not drawn. Either the GPU renderer is not in \
                             use, or the window has only just opened.",
                            )
                        };
                        ui.label(Label::new(status).style(muted.clone()));
                    },
                );
                ui.gpu_view(
                    Style::default()
                        .grow(1.0)
                        .shrink(1.0)
                        .basis(Length::Px(240.0))
                        .min_width(Length::Px(240.0))
                        .min_height(Length::Px(240.0)),
                    GpuView::new(VIEWPORT)
                        .label("Animated shader viewport")
                        .underlay(move |size| placeholder(size, time, tick)),
                );
            });
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let controls: Controls = Arc::new(Mutex::new(Shared::new()));
    run(
        AppOptions {
            title: "Glassmere / Shader viewport".into(),
            size: Size::new(1000.0, 640.0),
            frame_limit: smoke.then_some(3),
            gpu: Some(gpu_setup(controls.clone())),
            ..AppOptions::default()
        },
        ShaderDemo {
            controls,
            declarations: Cell::new(0),
        },
    )?;
    if smoke {
        println!("SHADER_SMOKE_OK");
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/reachable/mod.rs"]
mod reachable;

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere_testing::Harness;

    fn demo() -> Harness<ShaderDemo> {
        demo_in(Size::new(1000.0, 640.0))
    }

    fn demo_in(size: Size) -> Harness<ShaderDemo> {
        let mut harness = Harness::app(
            size,
            ShaderDemo {
                controls: Arc::new(Mutex::new(Shared::new())),
                declarations: Cell::new(0),
            },
        );
        // The viewport is told its size one frame after it appears.
        harness.run();
        harness.run();
        harness
    }

    #[test]
    fn the_default_window_shows_the_whole_page() {
        let harness = demo();
        assert_eq!(reachable::scroll(harness.context()).maximum, 0.0);
        assert_eq!(
            reachable::out_of_reach(harness.context()),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_narrow_window_puts_the_viewport_under_the_controls() {
        let mut harness = demo_in(Size::new(320.0, 240.0));
        assert_eq!(
            reachable::out_of_reach(harness.context()),
            Vec::<String>::new()
        );
        let viewport = harness.bounds(harness.by_label("Animated shader viewport"));
        assert!(
            viewport.width >= 240.0 && viewport.height >= 240.0,
            "{viewport:?}"
        );
        assert!(viewport.y > harness.bounds(harness.by_label("Restart")).y);
        reachable::scroll_to_end(&mut harness);
        let viewport = harness.bounds(harness.by_label("Animated shader viewport"));
        assert!(viewport.y + viewport.height <= 240.0, "{viewport:?}");
    }

    #[test]
    fn a_window_of_640_by_480_keeps_the_viewport_beside_the_controls() {
        let harness = demo_in(Size::new(640.0, 480.0));
        assert_eq!(
            reachable::out_of_reach(harness.context()),
            Vec::<String>::new()
        );
        let viewport = harness.bounds(harness.by_label("Animated shader viewport"));
        let controls = harness.bounds(harness.by_label("Restart"));
        assert!(
            viewport.x >= controls.x + controls.width,
            "{viewport:?} and {controls:?}"
        );
    }

    /// The floats a uniform buffer holds.
    fn floats(bytes: [u8; PARAMS_BYTES]) -> Vec<f32> {
        bytes
            .chunks(4)
            .map(|chunk| f32::from_ne_bytes(chunk.try_into().unwrap()))
            .collect()
    }

    /// Where the hole is in the scene.
    fn hole(harness: &Harness<ShaderDemo>) -> Rect {
        harness
            .context()
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Custom { rect, id } if *id == VIEWPORT => Some(*rect),
                _ => None,
            })
            .expect("the scene has the hole")
    }

    #[test]
    fn the_shader_declares_the_uniforms_and_the_entry_points_the_code_uses() {
        for text in [
            "fn vs_main(",
            "fn fs_main(",
            "@group(0) @binding(0) var<uniform> params: Params;",
            "a: vec4<f32>,",
            "b: vec4<f32>,",
        ] {
            assert!(SHADER.contains(text), "shader.wgsl lacks {text:?}");
        }
        // Two vec4s of f32, and nothing the Rust side does not write.
        assert_eq!(PARAMS_BYTES, 2 * 4 * 4);
    }

    /// Waits for a future on this thread. The wgpu futures used here are ready
    /// on native, so the park is never long.
    fn block_on<F: Future>(future: F) -> F::Output {
        struct Unpark(std::thread::Thread);
        impl std::task::Wake for Unpark {
            fn wake(self: Arc<Self>) {
                self.0.unpark();
            }
        }
        let waker = std::task::Waker::from(Arc::new(Unpark(std::thread::current())));
        let mut context = std::task::Context::from_waker(&waker);
        let mut future = std::pin::pin!(future);
        loop {
            if let std::task::Poll::Ready(output) = future.as_mut().poll(&mut context) {
                return output;
            }
            std::thread::park();
        }
    }

    /// The real `Drawing`: the shader module, the pipeline with the layout
    /// taken from the shader, and the bind group, on a device. The substring
    /// test above cannot tell valid WGSL from a typo; wgpu's validation can.
    ///
    /// Requires a graphics adapter (CI uses lavapipe). Run it with
    /// `cargo test -p glassmere-examples --example shader -- --ignored`.
    #[test]
    #[ignore = "requires a graphics adapter"]
    fn the_shader_compiles_into_a_pipeline_the_device_accepts() {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .expect("graphics adapter");
        let (device, _queue) =
            block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
        // A driver that cannot compile the shader reports it as an internal
        // error, wgpu's own checks as a validation error; without a scope
        // either would reach the device's handler and panic there.
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        drop(Drawing::new(&device, wgpu::TextureFormat::Rgba8UnormSrgb));
        let errors: Vec<String> = [block_on(validation.pop()), block_on(internal.pop())]
            .into_iter()
            .flatten()
            .map(|error| error.to_string())
            .collect();
        assert!(
            errors.is_empty(),
            "shader.wgsl does not build:\n{}",
            errors.join("\n")
        );
    }

    #[test]
    fn the_uniforms_hold_what_the_controls_say() {
        let mut shared = Shared::new();
        shared.resumed = None;
        shared.playing = false;
        shared.banked = Duration::from_millis(2500);
        shared.look = Look {
            zoom: 2.0,
            warp: 0.5,
            hue: 180.0,
        };
        let values = floats(shared.params(1.5));
        assert_eq!(values[..4], [2.5, 1.5, 2.0, 0.5]);
        assert!((values[4] - std::f32::consts::PI).abs() < 1e-6);
        assert_eq!(values[5..], [0.0, 0.0, 0.0]);
    }

    #[test]
    fn pausing_stops_the_clock_and_restart_sets_it_back() {
        let mut shared = Shared::new();
        shared.banked = Duration::from_secs(3);
        shared.resumed = None;
        shared.playing = false;
        assert_eq!(shared.time(), 3.0, "paused time stands still");

        shared.set_playing(true);
        assert!(shared.time() >= 3.0 && shared.time() < 4.0);
        shared.set_playing(false);
        let paused = shared.time();
        assert!(paused >= 3.0);
        assert_eq!(shared.time(), paused);

        shared.restart();
        assert_eq!(shared.time(), 0.0);
        shared.set_playing(true);
        shared.restart();
        assert!(shared.time() < 1.0 && shared.resumed.is_some());
    }

    #[test]
    fn the_hole_is_where_the_viewport_is_laid_out() {
        let harness = demo();
        let viewport = harness.by_label("Animated shader viewport");
        let bounds = harness.context().node(viewport).unwrap().bounds;
        let hole = hole(&harness);
        assert_eq!(hole, bounds);
        assert!(hole.width > 500.0 && hole.height > 500.0, "{hole:?}");
    }

    #[test]
    fn the_placeholder_is_behind_the_hole() {
        let harness = demo();
        let primitives = &harness.context().scene().primitives;
        let hole = primitives
            .iter()
            .position(
                |primitive| matches!(primitive, Primitive::Custom { id, .. } if *id == VIEWPORT),
            )
            .unwrap();
        let placeholder = primitives
            .iter()
            .position(|primitive| {
                matches!(primitive, Primitive::Text { text, .. } if text == "Shader viewport")
            })
            .expect("the labelled placeholder");
        assert!(
            placeholder < hole,
            "the hole covers it where there is a GPU"
        );
    }

    #[test]
    fn the_controls_reach_the_shared_state() {
        let mut harness = demo();
        harness.send(Msg::Zoom(2.5));
        harness.send(Msg::Warp(1.25));
        harness.send(Msg::Hue(90.0));
        let shared = lock(&harness.state().controls);
        assert_eq!(
            shared.look,
            Look {
                zoom: 2.5,
                warp: 1.25,
                hue: 90.0
            }
        );
        drop(shared);

        assert!(lock(&harness.state().controls).playing);
        harness.send(Msg::Playing(false));
        assert!(!lock(&harness.state().controls).playing);
        harness.send(Msg::Restart);
        assert_eq!(lock(&harness.state().controls).time(), 0.0);
    }

    #[test]
    fn the_switch_and_a_slider_send_their_messages_from_the_window() {
        let mut harness = demo();
        let switch = harness.by_label("Playing");
        harness.click(switch);
        assert!(!lock(&harness.state().controls).playing);

        let zoom = harness.by_label("Zoom");
        harness.focus(zoom);
        harness.press(glassmere::Key::ArrowRight);
        assert!(lock(&harness.state().controls).look.zoom > 1.6);
    }

    #[test]
    fn a_change_damages_the_whole_viewport_so_the_shader_draws_it_all_again() {
        let mut harness = demo();
        harness.send(Msg::Playing(false));
        let hole = hole(&harness);
        // Nothing animates and the clock is stopped; a slider is all that
        // changes, and the scene of the viewport must still change with it.
        harness.send(Msg::Hue(10.0));
        let covered = harness.context().damage_regions().iter().any(|region| {
            region.x <= hole.x
                && region.y <= hole.y
                && region.x + region.width >= hole.x + hole.width
                && region.y + region.height >= hole.y + hole.height
        });
        assert!(
            covered,
            "{hole:?} is not inside {:?}",
            harness.context().damage_regions()
        );
    }

    #[test]
    fn a_playing_view_asks_for_the_next_frame_and_a_paused_one_does_not() {
        let mut harness = demo();
        assert!(harness.context().animating());
        harness.send(Msg::Playing(false));
        // Let the switch finish its own short transition.
        for _ in 0..3 {
            harness.advance(Duration::from_secs(1));
        }
        assert!(!harness.context().animating());
    }
}
