//! One frame of a window: declaring the view, publishing accessibility,
//! presenting the scene, and the inspector's frame and GPU records.

use super::Application;
use crate::{
    AppOptions, Result, accessibility,
    conversions::{cursor_icon, resize_cursor},
    diagnostics, hot,
    reduced_motion::follow_system_motion,
    startup::report_startup,
    window::{Frame, Painter, Presented, SharedRenderer, WindowState, refresh_interval},
};
use glassmere_core::{Context, Event, FrameStats, Role};
use glassmere_devtools::Recorder;
use glassmere_render_wgpu::Renderer;
use glassmere_scene::{Color, Point, Primitive, Scene, Size};
use std::time::{Duration, Instant};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    event_loop::{ActiveEventLoop, ControlFlow},
    window::{CursorIcon, ImePurpose},
};

impl Application {
    /// Says so when a style asked for a font family that is not installed.
    /// The text is drawn in another one either way; the point is that the
    /// application finds out.
    fn check_families(
        context: &mut Context,
        seen: &mut std::collections::HashSet<String>,
        fonts: &glassmere_render_wgpu::TextSystem,
    ) {
        let missing: Vec<String> = context
            .requested_families()
            .into_iter()
            .filter(|name| !seen.contains(name) && !fonts.has_family(name))
            .collect();
        if missing.is_empty() {
            return;
        }
        for name in &missing {
            seen.insert(name.clone());
        }
        context.report_font(format!(
            "font families not installed, so another font is used: {}",
            missing.join(", ")
        ));
    }

    pub(crate) fn request_redraw(&self) {
        if let Some(state) = &self.state {
            // A window without a size, as a minimized one on Windows, cannot
            // be drawn, but what woke it still has to reach `update`.
            let size = state.window.inner_size();
            if size.width == 0 || size.height == 0 {
                self.turn_due.set(true);
            } else {
                if self.redraw_asked.get().is_none() {
                    self.redraw_asked.set(Some(Instant::now()));
                }
                state.window.request_redraw();
            }
        }
    }

    /// Runs the turn that is due without a redraw, if there is one. No frame
    /// follows it, so assistive technology hears of it here.
    pub(crate) fn undrawn_turn(&mut self) -> bool {
        let ran = self.turn_due.get() && self.turn();
        if ran {
            self.publish();
        }
        ran
    }

    /// Tells assistive technology what was declared since it last heard.
    fn publish(&mut self) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let scale = state.scale();
        if self.accessibility_requested
            && let Some(adapter) = &mut state.accessibility
        {
            adapter.update_if_active(|| {
                accessibility::tree(&self.context, &self.options.title, scale)
            });
            self.accessibility_requested = false;
        }
    }

    /// The frame of a window that cannot be drawn, or whose messages go before
    /// another window's or before the next key: the view declares, so
    /// messages, timers and requests go on, and nothing is presented. Says
    /// whether there was a window to run it for.
    pub(crate) fn turn(&mut self) -> bool {
        self.turn_due.set(false);
        self.redraw_asked.set(None);
        let Some(state) = self.state.as_mut() else {
            return false;
        };
        // The size it was last drawn at, or was to open at.
        let size = if self.logical_size == Size::default() {
            self.options.size
        } else {
            self.logical_size
        };
        self.context.set_now(self.started.elapsed());
        self.images.deliver(&mut self.context);
        let renderer = state.renderer.clone();
        let mut shared = renderer.borrow_mut();
        let stats = self
            .view
            .frame(&mut self.context, size, shared.renderer.text_system());
        state.pending_scene |= stats.scene_rebuilt;
        self.accessibility_requested |= stats.scene_rebuilt;
        self.hand_over();
        true
    }

    /// Runs turns for as long as `waits` says so of the context. Two let
    /// through what waits; the bound keeps a mistake there from hanging the
    /// application.
    pub(crate) fn turn_while(&mut self, waits: impl Fn(&Context) -> bool) {
        for _ in 0..8 {
            if !waits(&self.context) || !self.turn() {
                break;
            }
        }
    }

    /// Carries what a frame left for the desktop: the clipboard, new
    /// diagnostics and the images to load.
    fn hand_over(&mut self) {
        if let Some(clip) = self.context.take_clip() {
            self.clipboard.borrow_mut().write_clip(clip);
        }
        if self.context.take_paste_request() {
            let clip = self.clipboard.borrow_mut().read_clip();
            self.context.set_clip(clip);
        }
        // Each new framework diagnostic is printed once, unless the kernel's
        // `tracing` event for it is collected; the inspector (F12) lists them
        // with their nodes. They are collected in debug builds.
        let diagnostics = self.context.diagnostics();
        for entry in diagnostics.iter().skip(self.diagnostics_seen) {
            if !tracing::enabled!(target: "glassmere::diagnostics", tracing::Level::WARN) {
                crate::report(format_args!(
                    "glassmere diagnostic: {:?} at `{}`: {}",
                    entry.kind, entry.path, entry.message
                ));
            }
        }
        self.diagnostics_seen = diagnostics.len();
        self.images.request(&mut self.context, false);
    }

    pub(crate) fn set_overlay(&mut self, overlay: Vec<Primitive>) {
        if self.overlay != overlay {
            self.overlay = overlay;
            self.overlay_dirty = true;
            self.request_redraw();
        }
    }

    /// Takes the context's zoom, which `Effects::set_zoom` and the zoom
    /// keys change, and the system's text size: the window draws at the
    /// system's scale times both. The
    /// pointer stays where it is on the screen, which is somewhere else in
    /// the view's coordinates now, so the context is told where.
    fn follow_zoom(&mut self) {
        self.follow_system_text();
        let (zoom, text) = (f64::from(self.context.zoom()), self.system_text);
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if state.zoom == zoom && state.text_scale == text {
            return;
        }
        let kept = (state.zoom * state.text_scale / (zoom * text)) as f32;
        state.zoom = zoom;
        state.text_scale = text;
        self.accessibility_requested = true;
        self.pointer = Point {
            x: self.pointer.x * kept,
            y: self.pointer.y * kept,
        };
        if self.pointer_inside {
            self.input(Event::PointerMoved {
                position: self.pointer,
                modifiers: self.held(),
            });
        }
    }

    pub(super) fn redraw(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        self.redraw_asked.set(None);
        self.follow_zoom();
        self.contrast.follow(&mut self.context);
        let Some(state) = self.state.as_mut() else {
            return Ok(());
        };
        let size = state.window.inner_size();
        if size.width == 0 || size.height == 0 {
            // Assistive technology may ask for a minimized window's content.
            self.publish();
            return Ok(());
        }
        // This frame is the turn that was due.
        self.turn_due.set(false);
        let frame_started = Instant::now();
        let _frame_span = tracing::trace_span!("glassmere.frame").entered();
        let scale = state.scale() as f32;
        let shared_renderer = state.renderer.clone();
        let mut shared = shared_renderer.borrow_mut();
        let window_changed = shared.window != Some(state.window.id());
        // The same for every window of the device: switching it per window
        // would drop the readbacks that are still on their way.
        if let Painter::Gpu(renderer) = &mut shared.renderer {
            renderer.set_profiling(self.profile_gpu);
        }
        let logical_size = Size::new(size.width as f32 / scale, size.height as f32 / scale);
        self.logical_size = logical_size;
        self.context.set_now(self.started.elapsed());
        // What a title bar of the application's own needs to know about its
        // window before it draws itself.
        self.context.set_window_info(glassmere_core::WindowInfo {
            maximized: state.window.is_maximized(),
            focused: state.window.has_focus(),
        });
        // `gsettings` answers off the event loop and wakes it: take a newer
        // answer.
        follow_system_motion(
            &mut self.context,
            &mut self.motion_seen,
            self.options.reduced_motion,
        );
        // Images decoded in the background since the last frame.
        self.images.deliver(&mut self.context);
        let stats = self.view.frame(
            &mut self.context,
            logical_size,
            shared.renderer.text_system(),
        );
        // An `update` in this frame may have changed the zoom: this frame
        // was laid out at the old one, so the next lays out at the new.
        if f64::from(self.context.zoom()) != state.zoom {
            state.window.request_redraw();
        }
        Self::check_families(
            &mut self.context,
            &mut self.families_seen,
            shared.renderer.text_system(),
        );
        self.hand_over();
        // Files asked for the first time load right away; the next frame shows them.
        let now = Instant::now();
        if hot::load_fresh(&mut self.poller, &mut self.schedule, &mut self.context, now) {
            self.request_redraw();
        }
        // Publish semantics before surface acquisition: a timeout or occlusion
        // must not prevent assistive technologies receiving current state.
        self.accessibility_requested |= stats.scene_rebuilt;
        self.publish();
        self.present_frame(
            event_loop,
            &mut shared,
            stats,
            frame_started,
            window_changed,
            scale,
        )
    }

    /// Presents the declared frame and counts it.
    fn present_frame(
        &mut self,
        event_loop: &ActiveEventLoop,
        shared: &mut SharedRenderer,
        stats: FrameStats,
        frame_started: Instant,
        window_changed: bool,
        scale: f32,
    ) -> Result<()> {
        let Some(state) = self.state.as_mut() else {
            return Ok(());
        };
        let scene_changed = stats.scene_rebuilt;
        Self::sync_ime(state, &self.context, scale);
        // Keep invalidation until rendering succeeds. A timeout or lost surface
        // must not consume a scene update before its GPU data has been prepared.
        let carried = state.pending_scene;
        state.pending_scene |= scene_changed;
        if self.frames == 0 {
            diagnostics::checkpoint("first_layout", state.device());
        }
        Self::sync_cursor(state, &self.context);
        // The overlay is appended to a copy only while an inspector decorates
        // this window; ordinary frames render the retained scene directly.
        let decorated;
        let scene = if self.overlay.is_empty() {
            self.context.scene()
        } else {
            let base = self.context.scene();
            decorated = Scene {
                size: base.size,
                primitives: base
                    .primitives
                    .iter()
                    .chain(self.overlay.iter())
                    .cloned()
                    .collect(),
            };
            &decorated
        };
        let frame = Frame {
            scene,
            clear: clear_colour(&self.options, &self.context),
            changed: state.pending_scene || window_changed || self.overlay_dirty,
            // Only a frame that was declared knows what changed in it, and
            // only this window's own last frame is there to keep.
            damage: if partial_redraw(scene_changed, carried, window_changed, self.overlay_dirty) {
                self.context.damage_regions()
            } else {
                &[]
            },
            first: self.frames == 0,
        };
        let render = match &mut shared.renderer {
            Painter::Gpu(renderer) => state.present_gpu(renderer, frame)?,
            Painter::Cpu(renderer) => state.present_cpu(renderer, frame)?,
        };
        let render = match render {
            Presented::Drawn(render) => render,
            Presented::Skipped => return Ok(()),
            Presented::GpuLost => return self.recover_gpu(event_loop),
            Presented::Retry => {
                self.retry_pending = true;
                event_loop.set_control_flow(ControlFlow::WaitUntil(
                    Instant::now() + Duration::from_millis(100),
                ));
                return Ok(());
            }
        };
        state.pending_scene = false;
        self.overlay_dirty = false;
        // Fifo presentation paces a GPU window to the display while anything
        // animates; nothing paces the CPU renderer's presentation, so its
        // next frame waits for the display's next refresh by the clock.
        state.weigh_frame(render, self.options.gpu.is_some());
        let interval = match shared.renderer {
            Painter::Gpu(_) => None,
            Painter::Cpu(_) => Some(refresh_interval(&state.window)),
        };
        self.frame_due = None;
        match next_frame(self.context.animating(), interval, frame_started) {
            NextFrame::Idle => {}
            NextFrame::Now => state.window.request_redraw(),
            NextFrame::At(at) => self.frame_due = Some(at),
        }
        self.frames += 1;
        if self.frames == 1 {
            report_startup();
        }
        self.recorder.frame(stats, render, frame_started.elapsed());
        if matches!(self.frames, 60 | 600 | 6000) {
            Self::report_milestone(self.frames, &shared.renderer, state);
        }
        if let Some(limit) = self.options.frame_limit {
            if self.frames >= limit {
                self.close_requested = true;
            } else {
                state.window.request_redraw();
            }
        }
        if self.profile_gpu {
            Self::record_gpu_profile(&mut self.recorder, self.inspected, state, shared);
        }
        shared.window = Some(state.window.id());
        Ok(())
    }

    /// Tells the platform whether the focused node takes text, and where its
    /// caret is.
    fn sync_ime(state: &mut WindowState, context: &Context, scale: f32) {
        let ime_target = context.focused().filter(|_| context.accepts_text());
        if state.ime_target != ime_target {
            if state.ime_target.is_some() {
                state.window.set_ime_allowed(false);
            }
            if let Some(id) = ime_target {
                state.window.set_ime_allowed(true);
                // A password is not learned or suggested from; only the
                // platforms that support a purpose (Wayland) act on it.
                let password = context
                    .node(id)
                    .is_some_and(|node| node.semantics.role == Role::PasswordInput);
                state.window.set_ime_purpose(if password {
                    ImePurpose::Password
                } else {
                    ImePurpose::Normal
                });
            }
            state.ime_target = ime_target;
        }
        if state.ime_enabled
            && let Some(caret) = context.ime_cursor_rect()
        {
            // In pixels: winit's logical units leave the zoom out.
            state.window.set_ime_cursor_area(
                PhysicalPosition::new(caret.x * scale, caret.y * scale),
                PhysicalSize::new(caret.width.max(1.0) * scale, caret.height.max(1.0) * scale),
            );
        }
    }

    /// Sets the cursor the window shows for what the pointer is over.
    fn sync_cursor(state: &WindowState, context: &Context) {
        let grip = context.hovered().and_then(|id| context.resize_grip(id));
        // The window buttons keep the arrow, as the system's do. Windows sets
        // it over them itself, and a hand from here would fight it.
        state.window.set_cursor(if let Some(edge) = grip {
            resize_cursor(edge)
        } else {
            context
                .hovered()
                .map_or(CursorIcon::Default, |id| cursor_icon(context.cursor(id)))
        });
    }

    /// Writes the startup diagnostics of a frame count that has them.
    fn report_milestone(frames: u64, renderer: &Painter, state: &WindowState) {
        let stage = match frames {
            60 => "frame_60",
            600 => "frame_600",
            _ => "frame_6000",
        };
        if let Painter::Gpu(renderer) = renderer {
            diagnostics::render_statistics(stage, renderer.stats());
        }
        diagnostics::checkpoint(stage, state.device());
    }

    /// Hands the GPU times of the frames that completed to the windows that drew
    /// them, and the inspector the counters of this one.
    fn record_gpu_profile(
        recorder: &mut Recorder,
        inspected: bool,
        state: &WindowState,
        shared: &mut SharedRenderer,
    ) {
        let core_frame = recorder
            .frames()
            .back()
            .map_or(0, |record| record.stats.frame);
        let window = state.window.id();
        match &shared.renderer {
            // Nothing to measure, and the inspector says why rather than
            // showing counters that would all be zero.
            Painter::Cpu(_) => {
                if inspected {
                    recorder.gpu(
                        glassmere_devtools::GpuSnapshot {
                            adapter: state.adapter_name(),
                            software: true,
                            ..Default::default()
                        },
                        None,
                    );
                }
            }
            Painter::Gpu(renderer) => {
                let stats = renderer.stats();
                let routing = &mut shared.gpu;
                routing.drawn.push_back((stats.frames, window, core_frame));
                while routing.drawn.len() > 32 {
                    routing.drawn.pop_front();
                }
                // Whatever completed goes to the window that drew it, which may
                // not be this one.
                if let Some(profile) = renderer.gpu_profile()
                    && routing.routed != Some(profile.frame)
                {
                    routing.routed = Some(profile.frame);
                    if let Some((_, owner, frame)) = routing
                        .drawn
                        .iter()
                        .find(|(drawn, ..)| *drawn == profile.frame)
                    {
                        let passes = profile
                            .passes
                            .iter()
                            .map(|pass| (pass.label.clone(), pass.duration))
                            .collect();
                        // One entry per window that ever drew while an
                        // inspector was open, overwritten and never pruned; prune
                        // on window close if apps start opening thousands.
                        routing
                            .arrived
                            .insert(*owner, (*frame, profile.total, passes));
                    }
                }
                if inspected {
                    let arrived = routing.arrived.remove(&window);
                    let memory = stats.memory;
                    let snapshot = glassmere_devtools::GpuSnapshot {
                        adapter: state.adapter_name(),
                        software: false,
                        timestamps: renderer.timestamps_supported(),
                        passes: match &arrived {
                            Some((_, _, passes)) => passes.clone(),
                            None => recorder
                                .gpu_snapshot()
                                .map(|last| last.passes.clone())
                                .unwrap_or_default(),
                        },
                        draw_calls: stats.draw_calls as u32,
                        quads: stats.quads as u32,
                        text_batches: stats.text_batches as u32,
                        render_passes: stats.passes as u32,
                        memory: vec![
                            ("Vertex and uniform buffers".into(), memory.buffers),
                            ("Image atlas".into(), memory.image_atlas),
                            ("Image textures".into(), memory.image_textures),
                            ("Offscreen layers".into(), memory.layers),
                            ("Damage canvas".into(), memory.canvas),
                            ("Profiling".into(), memory.profiling),
                        ],
                        memory_peak: memory.peak,
                        driver: state
                            .device()
                            .and_then(Renderer::driver_memory)
                            .map(|driver| (driver.allocated, driver.reserved)),
                    };
                    recorder.gpu(snapshot, arrived.map(|(frame, total, _)| (frame, total)));
                }
            }
        }
    }
}

/// Whether a frame may redraw only the damage of its own declaration. A scene
/// change that an earlier frame did not draw (`carried`: that frame was
/// skipped or has to be retried) is in no declaration's damage, and the
/// renderer's canvas does not hold it: that frame redraws everything.
/// What a frame of this window is cleared to.
pub(super) fn clear_colour(options: &AppOptions, context: &Context) -> Color {
    options
        .background
        .filter(|_| !context.high_contrast())
        .unwrap_or(context.theme().window)
}

fn partial_redraw(
    scene_changed: bool,
    carried: bool,
    window_changed: bool,
    overlay_dirty: bool,
) -> bool {
    scene_changed && !carried && !window_changed && !overlay_dirty
}

/// When a window draws its next frame by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NextFrame {
    /// Nothing animates: the next frame waits for input or a wake.
    Idle,
    /// At once: presenting the frame waits for the display.
    Now,
    /// Not before then: nothing waits for the display.
    At(Instant),
}

/// The frame after one that started at `last`. `interval` is the display's
/// refresh interval for a window whose presentation does not wait for the
/// display (the CPU renderer), `None` for one whose does (the GPU's Fifo).
fn next_frame(animating: bool, interval: Option<Duration>, last: Instant) -> NextFrame {
    match (animating, interval) {
        (false, _) => NextFrame::Idle,
        (true, None) => NextFrame::Now,
        (true, Some(interval)) => NextFrame::At(last + interval),
    }
}

#[cfg(test)]
mod tests {
    use super::{NextFrame, next_frame, partial_redraw};
    use std::time::{Duration, Instant};

    #[test]
    fn a_gpu_window_that_animates_asks_for_its_next_frame_at_once() {
        assert_eq!(next_frame(true, None, Instant::now()), NextFrame::Now);
    }

    #[test]
    fn a_cpu_window_that_animates_waits_one_refresh_after_its_frame_started() {
        let last = Instant::now();
        let interval = Duration::from_micros(16_667);
        assert_eq!(
            next_frame(true, Some(interval), last),
            NextFrame::At(last + interval)
        );
    }

    #[test]
    fn a_window_that_does_not_animate_waits_for_input() {
        let last = Instant::now();
        assert_eq!(next_frame(false, None, last), NextFrame::Idle);
        let interval = Duration::from_millis(16);
        assert_eq!(next_frame(false, Some(interval), last), NextFrame::Idle);
    }

    #[test]
    fn only_a_frame_with_nothing_carried_over_redraws_its_own_damage() {
        assert!(partial_redraw(true, false, false, false));
        assert!(!partial_redraw(false, false, false, false));
        // The frame before was skipped (occluded, outdated, lost) or retried.
        assert!(!partial_redraw(true, true, false, false));
        assert!(!partial_redraw(true, false, true, false));
        assert!(!partial_redraw(true, false, false, true));
    }
}
