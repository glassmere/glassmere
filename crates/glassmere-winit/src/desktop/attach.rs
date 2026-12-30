//! Making a window: where it opens, its attributes, and the surface and renderer
//! it gets, shared with another window's when there is one.

use super::{AppOptions, Desktop, StartupShow, WindowKey};
use crate::{
    Placement, Result, RunError, diagnostics,
    graphics::{self, Demand, LossLadder},
    hot, placement,
    window::{Painter, Surfaces, WindowState},
};
use std::sync::Arc;
use winit::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize, Position},
    event_loop::ActiveEventLoop,
    monitor::MonitorHandle,
    window::{Window, WindowAttributes},
};

/// What a window can take of `screen` where the system says so, which is on
/// Windows: all but the taskbar.
#[cfg(target_os = "windows")]
fn room(screen: &MonitorHandle) -> Option<placement::ScreenRect> {
    use winit::platform::windows::MonitorHandleExtWindows;
    let (left, top, right, bottom) = glassmere_win32::work_area(screen.hmonitor())?;
    Some(placement::ScreenRect {
        x: left,
        y: top,
        width: right.abs_diff(left),
        height: bottom.abs_diff(top),
    })
}

/// What the frame and the title bar of the system add to a window on `screen`,
/// where that is known before there is a window.
#[cfg(target_os = "windows")]
fn frame(screen: &MonitorHandle) -> (u32, u32) {
    glassmere_win32::frame_size((screen.scale_factor() * 96.0).round() as u32)
}

#[cfg(not(target_os = "windows"))]
fn frame(_: &MonitorHandle) -> (u32, u32) {
    (0, 0)
}

#[cfg(not(target_os = "windows"))]
fn room(_: &MonitorHandle) -> Option<placement::ScreenRect> {
    None
}

/// A raster image as winit's window icon, which takes straight alpha.
fn window_icon(image: &glassmere_scene::Image) -> Option<winit::window::Icon> {
    let (width, height, pixels) = image.pixels()?;
    winit::window::Icon::from_rgba(crate::input::straight_rgba(pixels), width, height)
        .inspect_err(|error| tracing::warn!("window icon not used: {error}"))
        .ok()
}

impl WindowState {
    pub(super) fn sharing(window: Arc<Window>, source: &Self) -> Result<Self> {
        let Surfaces::Gpu {
            instance,
            adapter,
            device,
            queue,
            config,
            lost,
            ..
        } = &source.surfaces
        else {
            let Surfaces::Cpu { context, .. } = &source.surfaces else {
                unreachable!()
            };
            let mut state = Self::cpu(window, context.clone(), Some(source.renderer.clone()))?;
            state.demand = source.demand.as_ref().map(|_| Demand::default());
            return Ok(state);
        };
        let surface = instance
            .create_surface(window.clone())
            .map_err(RunError::gpu)?;
        let capabilities = surface.get_capabilities(adapter);
        if !capabilities.formats.contains(&config.format) {
            return Err(RunError::Graphics(
                "new window cannot present using the shared graphics device and format".into(),
            ));
        }
        let size = window.inner_size();
        let [width, height] = graphics::surface_extent(
            [size.width, size.height],
            device.limits().max_texture_dimension_2d,
        );
        let config = wgpu::SurfaceConfiguration {
            width,
            height,
            present_mode: graphics::offered_or_fifo(
                config.present_mode,
                &capabilities.present_modes,
            ),
            ..config.clone()
        };
        // A refused surface is found lost at the first frame, which recovers.
        let configured = graphics::configure(&surface, device, &config)
            .inspect_err(|error| tracing::warn!("{error}"))
            .is_ok();
        #[cfg(feature = "diagnostics")]
        #[expect(
            clippy::print_stderr,
            reason = "diagnostics output, read by hand when measuring"
        )]
        {
            eprintln!("GPU_SHARED_DEVICE window={:?}", window.id());
        }
        Ok(Self {
            surfaces: Surfaces::Gpu {
                instance: instance.clone(),
                adapter: adapter.clone(),
                device: device.clone(),
                queue: queue.clone(),
                surface,
                config,
                configured,
                lost: lost.clone(),
            },
            renderer: source.renderer.clone(),
            pending_scene: true,
            accessibility: None,
            window,
            ime_target: None,
            ime_enabled: false,
            zoom: 1.0,
            text_scale: 1.0,
            gpu_loss: LossLadder::default(),
            demand: None,
        })
    }
}

impl Desktop {
    /// The screen a window should open on, or `None` to leave it to the
    /// system; `placement::choose_screen` says which sources each placement
    /// asks. A named screen that is not there falls back to the primary one,
    /// so unplugging a monitor does not hide a window.
    fn screen_for(
        &self,
        event_loop: &ActiveEventLoop,
        owner: Option<WindowKey>,
        placement: &Placement,
    ) -> Option<winit::monitor::MonitorHandle> {
        placement::choose_screen(
            placement,
            || {
                owner
                    .and_then(|key| self.windows.get(&key)?.state.as_ref())
                    .and_then(|state| state.window.current_monitor())
            },
            || self.pointer_screen(event_loop),
            |name| {
                placement::screen_named(
                    event_loop
                        .available_monitors()
                        .map(|screen| (screen.clone(), screen.name())),
                    name,
                )
            },
            || {
                event_loop
                    .primary_monitor()
                    .or_else(|| event_loop.available_monitors().next())
            },
        )
    }

    /// The screen the pointer is on, as far as the host can tell. winit 0.30
    /// has no query for the pointer's position or for the screen at a point,
    /// so this uses the last position winit reported to a window of this
    /// application whose pointer has not left it (`Application::pointer_inside`).
    /// That position, taken to desktop pixels with the window's inner position,
    /// is looked up among the screens; where the window cannot report its
    /// position (`Window::inner_position` fails), the screen the window is on
    /// stands in. `None` when no window has the pointer.
    fn pointer_screen(
        &self,
        event_loop: &ActiveEventLoop,
    ) -> Option<winit::monitor::MonitorHandle> {
        let key = self
            .focused
            .filter(|key| self.windows.get(key).is_some_and(|app| app.pointer_inside))
            .or_else(|| {
                self.windows
                    .iter()
                    .filter(|(_, app)| app.pointer_inside)
                    .map(|(key, _)| *key)
                    .min_by_key(|key| key.0)
            })?;
        let app = self.windows.get(&key)?;
        app.screen_pointer()
            .and_then(|at| {
                placement::screen_at(
                    event_loop.available_monitors().map(|screen| {
                        let (position, size) = (screen.position(), screen.size());
                        let rect = placement::ScreenRect {
                            x: position.x,
                            y: position.y,
                            width: size.width,
                            height: size.height,
                        };
                        (screen, rect)
                    }),
                    at,
                )
            })
            .or_else(|| app.state.as_ref()?.window.current_monitor())
    }

    pub(super) fn attach(
        &self,
        event_loop: &ActiveEventLoop,
        options: &AppOptions,
        owner: Option<WindowKey>,
        startup: StartupShow,
    ) -> Result<WindowState> {
        let mut attributes = Self::window_attributes(options);
        // Where the window opens, when the application asked for something
        // other than what the system would do.
        let mut screen = self.screen_for(event_loop, owner, &options.placement);
        // A development restart puts the first window back where it was.
        if owner.is_none()
            && self.windows.is_empty()
            && let Some(saved) = hot::saved_window()
        {
            attributes = attributes
                .with_inner_size(LogicalSize::new(saved.width, saved.height))
                .with_position(winit::dpi::PhysicalPosition::new(saved.x, saved.y));
        } else if let Some(remembered) = options
            .window_state
            .as_deref()
            // The first time only: a window made again after a suspend
            // keeps where it was in this run.
            .filter(|_| owner.is_none() && !self.opened)
            .and_then(crate::window_memory::load)
        {
            // Where the user left it the last time, if that is still on a
            // screen; the system places it otherwise.
            attributes = attributes
                .with_inner_size(LogicalSize::new(remembered.width, remembered.height))
                .with_maximized(remembered.maximized);
            // A maximized window is not centred: moving it would take it off
            // the screen's work area.
            if remembered.maximized {
                screen = None;
            }
            if let Some((x, y)) = remembered.position {
                let screens = event_loop.available_monitors().map(|screen| {
                    let (corner, size) = (screen.position(), screen.size());
                    crate::window_memory::Screen {
                        x: corner.x,
                        y: corner.y,
                        width: size.width,
                        height: size.height,
                    }
                });
                if crate::window_memory::on_a_screen(x, y, screens) {
                    attributes = attributes.with_position(winit::dpi::PhysicalPosition::new(x, y));
                    screen = None;
                }
            }
        }
        // What the program that started this one asked, which stands over what
        // was remembered. A maximized window is not centred, as above.
        if startup.maximized {
            screen = None;
        }
        attributes = startup.apply(attributes);
        if Self::fit(event_loop, screen.as_ref(), &mut attributes) {
            screen = None;
        }
        #[cfg(target_os = "windows")]
        if let Some(owner) = owner.and_then(|key| self.windows.get(&key)?.state.as_ref()) {
            use winit::platform::windows::WindowAttributesExtWindows;
            use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(handle) = owner.window.window_handle()
                && let RawWindowHandle::Win32(win32) = handle.as_raw()
            {
                attributes = attributes.with_owner_window(win32.hwnd.get());
            }
        }
        #[cfg(not(target_os = "windows"))]
        let _ = owner;
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .map_err(|error| RunError::Window(Box::new(error)))?,
        );
        #[cfg(target_os = "windows")]
        if !options.decorations {
            crate::application::frame_shadow(&window);
        }
        // Centred by the frame the user sees, which is only known once the
        // window exists, and in the screen's own pixels.
        if let Some(screen) = screen {
            Self::centre(&window, &screen);
        }
        diagnostics::checkpoint("native_window", None);
        let mut state = self.window_state(window, event_loop, options)?;
        // What the application draws itself, now that there is a renderer to
        // register it with. A window without an adapter has none.
        if let Some(setup) = &options.gpu
            && let Painter::Gpu(renderer) = &mut state.renderer.borrow_mut().renderer
            && let Ok(mut setup) = setup.0.lock()
        {
            setup(renderer);
        }
        state.accessibility = Some(accesskit_winit::Adapter::with_event_loop_proxy(
            event_loop,
            &state.window,
            self.proxy.clone(),
        ));
        state.window.request_redraw();
        Ok(state)
    }

    /// The attributes a window of these options is made with, before where it
    /// opens is decided.
    fn window_attributes(options: &AppOptions) -> WindowAttributes {
        let mut attributes = Window::default_attributes()
            .with_visible(false)
            .with_title(&options.title)
            .with_decorations(options.decorations)
            .with_resizable(options.resizable)
            .with_inner_size(LogicalSize::new(options.size.width, options.size.height));
        if let Some(min) = options.min_size {
            attributes = attributes.with_min_inner_size(LogicalSize::new(min.width, min.height));
        }
        if let Some(max) = options.max_size {
            attributes = attributes.with_max_inner_size(LogicalSize::new(max.width, max.height));
        }
        if let Some(icon) = options.icon.as_ref().and_then(window_icon) {
            attributes = attributes.with_window_icon(Some(icon));
        }
        // What the desktop matches against a `.desktop` file for the
        // taskbar icon and grouping. Without it a Wayland compositor has
        // nothing to go on and shows a generic icon.
        #[cfg(all(
            unix,
            not(any(target_os = "macos", target_os = "ios", target_os = "android"))
        ))]
        {
            let id = options.resolved_app_id();
            attributes = winit::platform::wayland::WindowAttributesExtWayland::with_name(
                attributes, &id, "",
            );
            attributes =
                winit::platform::x11::WindowAttributesExtX11::with_name(attributes, &id, &id);
        }
        // A window without the system's frame keeps the system's rounded
        // corners on Windows 11, and its shadow once it exists.
        #[cfg(target_os = "windows")]
        if !options.decorations {
            use winit::platform::windows::{CornerPreference, WindowAttributesExtWindows};
            attributes = attributes.with_corner_preference(CornerPreference::Round);
        }
        attributes
    }

    /// Makes a window that is larger than its screen as large as there is room
    /// for, and says whether it did: what is past the edge, such as the
    /// buttons of a title bar the window draws itself, is out of reach. The
    /// scale of the screen can do that to a size that fits elsewhere. It counts
    /// for a maximized window too, which has this size once it is restored.
    ///
    /// The screen is the one the window was on, else `screen`, else the
    /// primary one. Wayland names none, and there the compositor has the say.
    /// A window that cannot be resized keeps its size.
    fn fit(
        event_loop: &ActiveEventLoop,
        screen: Option<&MonitorHandle>,
        attributes: &mut WindowAttributes,
    ) -> bool {
        let rect = |screen: &MonitorHandle| {
            let (corner, size) = (screen.position(), screen.size());
            placement::ScreenRect {
                x: corner.x,
                y: corner.y,
                width: size.width,
                height: size.height,
            }
        };
        // Only a window that was open before has a position by now, in pixels.
        let corner = match attributes.position {
            Some(Position::Physical(at)) => Some((at.x, at.y)),
            _ => None,
        };
        let was_on = corner.and_then(|(x, y)| {
            let screens = event_loop.available_monitors();
            // Inside of the corner, which can lie a little off the screen.
            let grip = (f64::from(x) + 50.0, f64::from(y) + 15.0);
            placement::screen_at(screens.map(|screen| (screen.clone(), rect(&screen))), grip)
        });
        let Some(screen) = was_on
            .or_else(|| screen.cloned())
            .or_else(|| event_loop.primary_monitor())
        else {
            return false;
        };
        let Some(size) = attributes.inner_size.filter(|_| attributes.resizable) else {
            return false;
        };
        let size = size.to_physical::<u32>(screen.scale_factor());
        let all = event_loop.available_monitors();
        let several = (all.count() > 1)
            .then(|| placement::around(event_loop.available_monitors().map(|one| rect(&one))))
            .flatten();
        let room = room(&screen).unwrap_or_else(|| rect(&screen));
        let frame = if attributes.decorations {
            frame(&screen)
        } else {
            (0, 0)
        };
        let outer = (size.width + frame.0, size.height + frame.1);
        let Some((corner, outer)) = placement::fitted(outer, corner, room, several) else {
            return false;
        };
        let inner = (
            outer.0.saturating_sub(frame.0),
            outer.1.saturating_sub(frame.1),
        );
        attributes.inner_size = Some(PhysicalSize::<u32>::from(inner).into());
        attributes.position = Some(PhysicalPosition::<i32>::from(corner).into());
        true
    }

    /// Moves a window to the centre of a screen, by the frame the user sees.
    fn centre(window: &Window, screen: &winit::monitor::MonitorHandle) {
        let (size, screen_size, corner) = (window.outer_size(), screen.size(), screen.position());
        let (x, y) = placement::centered_corner(
            placement::ScreenRect {
                x: corner.x,
                y: corner.y,
                width: screen_size.width,
                height: screen_size.height,
            },
            (size.width, size.height),
        );
        window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
    }

    /// The state of a new window: sharing the renderer of a window that has
    /// one, or with a renderer of its own.
    fn window_state(
        &self,
        window: Arc<Window>,
        event_loop: &ActiveEventLoop,
        options: &AppOptions,
    ) -> Result<WindowState> {
        // A device that was lost is not shared: the window makes its own. Of
        // the others, one that has the GPU comes first: a window can have
        // stayed on the CPU renderer when the rest took the device.
        if let Some(source) = self
            .windows
            .values()
            .filter_map(|app| app.state.as_ref().filter(|state| !state.gpu_lost()))
            .min_by_key(|state| matches!(state.surfaces, Surfaces::Cpu { .. }))
        {
            WindowState::sharing(window, source)
        } else {
            let state = pollster::block_on(WindowState::new(
                window,
                event_loop,
                &self.graphics,
                &self.wake,
            ))?;
            // The application's own fonts, once, for every window that
            // shares this renderer.
            let mut shared = state.renderer.borrow_mut();
            for font in &options.fonts {
                if shared.renderer.text_system().add_font(font) == 0 {
                    crate::report(format_args!(
                        "glassmere: a font in AppOptions::fonts is not a font file that can be read"
                    ));
                }
            }
            drop(shared);
            Ok(state)
        }
    }
}
