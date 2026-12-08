//! The event loop and the windows it owns. `Desktop` is the winit
//! application handler: it opens and closes windows, routes each event to
//! the `Application` of its window, and does what concerns more than one of
//! them: the windows an `App` opens from `update`, native modal dialogs,
//! inspector windows and drags carried from one window to another.
use crate::{
    AppOptions, Declare, Placement, Result, RunError, ThemeChoice,
    application::Application,
    diagnostics,
    graphics::{self, GraphicsOptions, LossLadder},
    hot, input, placement,
    wakeup::{UserEvent, WakeHandle},
    window::{Painter, Surfaces, WindowState},
};
use glassmere_core::{App, Context, Event, FrameStats, Ui};
use glassmere_render_wgpu::TextSystem;
use glassmere_scene::Size;
use std::{cell::RefCell, rc::Rc, sync::Arc};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::{Window, WindowAttributes, WindowId},
};
// A window of an application, as `Effects::open_window` names it.
use glassmere_core::WindowId as AppWindow;
use glassmere_core::{AppDriver, Effects, Pacing, TextMeasurer};
use glassmere_devtools::{
    ExportStatus, Inspector, InspectorModel, InspectorMsg, InspectorResponse,
};
use std::{
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
};

pub(crate) type View = Box<dyn Declare>;
/// What `update` asked for and the host has not carried out yet.
type AppRequests = (
    Vec<(AppWindow, glassmere_core::WindowRequest)>,
    Vec<AppWindow>,
);
/// The window `run` opens first. Its view is `App::view`.
const MAIN: AppWindow = AppWindow::MAIN;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct WindowKey(pub u64);

/// The key of the window `run` opens first.
const MAIN_KEY: WindowKey = WindowKey(1);
/// The key of the second window; each window after it takes the next number.
const FIRST_EXTRA_KEY: u64 = 2;

/// The application's first window. Its setup also returns the host of the
/// windows `update` opens.
pub(crate) fn run_single(
    options: AppOptions,
    setup: impl FnOnce(WakeHandle) -> (View, Option<Box<dyn Hosting>>),
) -> Result<()> {
    diagnostics::checkpoint("process", None);
    // Before the event loop: a start that hands itself over opens nothing.
    let instance = match options
        .single_instance
        .then(|| crate::instance::claim(&options.resolved_app_id()))
        .flatten()
    {
        Some(crate::instance::Claim::Handed) => return Ok(()),
        Some(crate::instance::Claim::First(instance)) => Some(instance),
        None => None,
    };
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(RunError::event_loop)?;
    let proxy = event_loop.create_proxy();
    if let Some(instance) = instance {
        let proxy = proxy.clone();
        // Once the loop has ended the start is not taken, and not answered.
        instance.serve(move |arrival| proxy.send_event(UserEvent::Launched(arrival)).is_ok());
    }
    let wake = WakeHandle::new(proxy.clone());
    // Linux: ask the desktop in the background while the adapter is
    // enumerated, so the first frame is normally right.
    crate::reduced_motion::probe_system_motion(&wake, options.reduced_motion);
    crate::high_contrast::probe_system_contrast(&wake);
    if options.follow_system_text_size {
        crate::system_motion::refresh_text(&wake);
    }
    let (view, hosting) = setup(wake.clone());
    crate::platform::wake_on_menu_events(wake.clone());
    diagnostics::checkpoint("event_loop", None);
    let graphics = options.graphics.clone();
    let mut desktop = Desktop::new(
        proxy,
        wake,
        Arc::new(AtomicU64::new(FIRST_EXTRA_KEY)),
        graphics,
    );
    if hosting.is_some() {
        desktop.app_windows.insert(MAIN, MAIN_KEY);
    }
    desktop.hosting = hosting;
    desktop.pending.push(Pending {
        key: MAIN_KEY,
        options,
        view,
        owner: None,
    });
    run(event_loop, desktop)
}

fn run(event_loop: EventLoop<UserEvent>, mut desktop: Desktop) -> Result<()> {
    event_loop.set_control_flow(ControlFlow::Wait);
    let result = event_loop.run_app(&mut desktop);
    desktop.wake.close();
    result.map_err(RunError::event_loop)?;
    match desktop.error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// Where a window `update` opened goes: centred on its owner's screen when
/// the request names an owner, and wherever the system puts it otherwise.
fn requested_placement(request: &glassmere_core::WindowRequest) -> Placement {
    if request.modal_owner.is_some() {
        Placement::WithOwner
    } else {
        Placement::System
    }
}

/// The options of a window `update` opened: the main window's, with the
/// title and size it asked for and the placement `requested_placement` gives.
fn window_options(main: &AppOptions, request: glassmere_core::WindowRequest) -> AppOptions {
    AppOptions {
        title: request.title.clone(),
        size: request.size.unwrap_or(AppOptions::default().size),
        placement: requested_placement(&request),
        // One file holds one window: the main one.
        window_state: None,
        ..main.clone()
    }
}

/// Whether the failure of a window ends the application: only the main
/// window's does, and its error is what `run` returns. Any other window's is
/// reported and the window closes alone.
fn ends_application(run_error: &mut Option<RunError>, key: WindowKey, error: RunError) -> bool {
    if key == MAIN_KEY {
        *run_error = Some(error);
        return true;
    }
    crate::report(format_args!(
        "glassmere: a window was closed after an error: {error}"
    ));
    false
}

/// A raster image as winit's window icon, which takes straight alpha.
fn window_icon(image: &glassmere_scene::Image) -> Option<winit::window::Icon> {
    let (width, height, pixels) = image.pixels()?;
    winit::window::Icon::from_rgba(crate::input::straight_rgba(pixels), width, height)
        .inspect_err(|error| tracing::warn!("window icon not used: {error}"))
        .ok()
}

/// A window asked for before the event loop resumed, when windows can first
/// be created.
struct Pending {
    key: WindowKey,
    options: AppOptions,
    view: View,
    owner: Option<WindowKey>,
}

/// What the desktop asks of an application run with `run`, whatever its
/// state is. The windows it opens and closes come from `update`.
pub(crate) trait Hosting {
    /// The view of a window `update` opened.
    fn open_view(&self, window: AppWindow) -> View;
    /// What `update` asked to open and to close since the last call.
    fn take_requests(&mut self) -> AppRequests;
    /// The windows whose view a batch made due, which need a frame.
    fn due(&self) -> Vec<AppWindow>;
    /// The application was started again; see `App::launched_again`.
    fn launched_again(&mut self, launch: glassmere_core::Launch);
    /// A window is gone; its pacing goes with it. `by_app` when `update`
    /// closed it, otherwise the app is told and its answer is a request.
    fn closed(&mut self, window: AppWindow, by_app: bool);
    /// The user or the OS asked to close a window: whether the application
    /// lets it go, see `App::close_requested`.
    fn close_requested(&mut self, window: AppWindow) -> bool;
    /// The event loop ended; see `App::exiting`.
    fn exiting(&mut self);
}

/// The state every window of an application with `run` declares from:
/// the `App`, its driver with the one message queue, and each window's pacing.
struct Shared<A: App> {
    app: A,
    driver: AppDriver<A::Message>,
    windows: HashMap<AppWindow, Pacing>,
    opened: Vec<(AppWindow, glassmere_core::WindowRequest)>,
    closed: Vec<AppWindow>,
}

impl<A: App> Shared<A> {
    /// One window's frame. Its batch runs on its own context; when the batch
    /// changed what views read, every window's view is due.
    fn frame(
        &mut self,
        window: AppWindow,
        context: &mut Context,
        size: Size,
        text: &mut impl TextMeasurer,
    ) -> FrameStats {
        let (messages, dirty) = self.driver.batch_in(window, &mut self.app, context);
        let (opened, closed) = self.driver.take_windows();
        self.opened.extend(opened);
        self.closed.extend(closed);
        if dirty {
            for pacing in self.windows.values_mut() {
                pacing.invalidate();
            }
        }
        let mut pacing = self.windows.remove(&window).unwrap_or_default();
        let stats = self.driver.declare(
            &self.app,
            context,
            size,
            text,
            (window != MAIN).then_some(window),
            &mut pacing,
            messages,
        );
        self.windows.insert(window, pacing);
        stats
    }
}

/// The host of an application run with `run`, shared with its windows.
struct AppHost<A: App> {
    shared: Rc<RefCell<Shared<A>>>,
}

impl<A: App> Hosting for AppHost<A> {
    fn launched_again(&mut self, launch: glassmere_core::Launch) {
        let mut shared = self.shared.borrow_mut();
        let shared = &mut *shared;
        shared.driver.launched_again(&mut shared.app, launch);
        let (opened, closed) = shared.driver.take_windows();
        shared.opened.extend(opened);
        shared.closed.extend(closed);
        for pacing in shared.windows.values_mut() {
            pacing.invalidate();
        }
    }

    fn open_view(&self, window: AppWindow) -> View {
        self.shared.borrow_mut().windows.entry(window).or_default();
        Box::new(WindowView {
            shared: self.shared.clone(),
            window,
        })
    }

    fn take_requests(&mut self) -> AppRequests {
        let mut shared = self.shared.borrow_mut();
        (
            std::mem::take(&mut shared.opened),
            std::mem::take(&mut shared.closed),
        )
    }

    fn due(&self) -> Vec<AppWindow> {
        let shared = self.shared.borrow();
        let mut due: Vec<_> = shared
            .windows
            .iter()
            .filter(|(_, pacing)| pacing.invalidated())
            .map(|(window, _)| *window)
            .collect();
        // Something aimed at a window other than the one that ran `update`
        // is applied by that window's own batch.
        for window in shared.driver.awaiting() {
            if !due.contains(&window) {
                due.push(window);
            }
        }
        due
    }

    fn closed(&mut self, window: AppWindow, by_app: bool) {
        let mut shared = self.shared.borrow_mut();
        let shared = &mut *shared;
        shared.windows.remove(&window);
        if by_app || window == MAIN {
            return;
        }
        shared.driver.window_closed(&mut shared.app, window);
        let (opened, closed) = shared.driver.take_windows();
        shared.opened.extend(opened);
        shared.closed.extend(closed);
        for pacing in shared.windows.values_mut() {
            pacing.invalidate();
        }
    }

    fn close_requested(&mut self, window: AppWindow) -> bool {
        let mut shared = self.shared.borrow_mut();
        let shared = &mut *shared;
        let closes = shared.driver.close_requested(&mut shared.app, window);
        let (opened, closed) = shared.driver.take_windows();
        shared.opened.extend(opened);
        shared.closed.extend(closed);
        for pacing in shared.windows.values_mut() {
            pacing.invalidate();
        }
        closes
    }

    fn exiting(&mut self) {
        let shared = &mut *self.shared.borrow_mut();
        shared.driver.exiting(&mut shared.app);
    }
}

/// One window of an application run with `run`. It declares through the
/// shared state, with `App::view` for the main window and `App::view_window`
/// for the others.
struct WindowView<A: App> {
    shared: Rc<RefCell<Shared<A>>>,
    window: AppWindow,
}

impl<A: App> Declare for WindowView<A> {
    fn frame(&mut self, context: &mut Context, size: Size, text: &mut TextSystem) -> FrameStats {
        self.shared
            .borrow_mut()
            .frame(self.window, context, size, text)
    }

    fn hot_state(&mut self, _: &mut Context, _: Size, _: &mut TextSystem) -> String {
        self.shared.borrow().app.save_state().unwrap_or_default()
    }

    fn invalidate(&mut self) {
        self.shared
            .borrow_mut()
            .windows
            .entry(self.window)
            .or_default()
            .invalidate();
    }

    /// The application's state is one, so only the main window saves it.
    fn saves_state(&self) -> bool {
        self.window == MAIN
    }
}

/// Runs an application: its first window declares with `App::view`, and the
/// windows `Effects::open_window` opens declare with `App::view_window`.
pub(crate) fn run_app<A: App>(options: AppOptions, app: A) -> Result<()> {
    run_single(options, |wake| {
        let shared = Rc::new(RefCell::new(Shared {
            app,
            driver: AppDriver::new(move || wake.wake()),
            windows: HashMap::new(),
            opened: Vec::new(),
            closed: Vec::new(),
        }));
        let view: View = Box::new(WindowView {
            shared: shared.clone(),
            window: MAIN,
        });
        let host: Box<dyn Hosting> = Box::new(AppHost { shared });
        (view, Some(host))
    })
}

struct InspectorShared {
    inspector: Inspector,
    model: InspectorModel,
    response: InspectorResponse,
}

/// The inspector's window as an application: its messages are
/// `InspectorMsg`, and what it asks of the inspected window collects in the
/// shared response.
struct InspectorApp {
    shared: Rc<RefCell<InspectorShared>>,
}

impl App for InspectorApp {
    type Message = InspectorMsg;

    fn update(&mut self, message: InspectorMsg, _: &mut Effects<'_, InspectorMsg>) {
        let shared = &mut *self.shared.borrow_mut();
        let response = shared.inspector.update(message, &shared.model);
        shared.response.export_csv |= response.export_csv;
        shared.response.focus = response.focus.or(shared.response.focus);
    }

    fn view(&self, ui: &mut Ui<'_, InspectorMsg>) {
        let shared = self.shared.borrow();
        shared.inspector.view(ui, &shared.model);
    }
}

/// The inspector window's declaration. The model is replaced before every
/// frame, so its view is always due.
struct InspectorView {
    app: InspectorApp,
    driver: AppDriver<InspectorMsg>,
    pacing: Pacing,
}

impl Declare for InspectorView {
    fn frame(&mut self, context: &mut Context, size: Size, text: &mut TextSystem) -> FrameStats {
        let (messages, _) = self.driver.batch(&mut self.app, context);
        self.pacing.invalidate();
        self.driver.declare(
            &self.app,
            context,
            size,
            text,
            None,
            &mut self.pacing,
            messages,
        )
    }

    fn hot_state(&mut self, _: &mut Context, _: Size, _: &mut TextSystem) -> String {
        String::new()
    }
}

struct InspectorLink {
    target: WindowKey,
    shared: Rc<RefCell<InspectorShared>>,
}

/// A drag that has left the window it started in. The pointer stays
/// captured by that window while a button is held, so its events are what
/// carry the payload over the others.
struct Crossing {
    source: WindowKey,
    /// The window holding the payload now, if the pointer is over one.
    over: Option<WindowKey>,
    payload: glassmere_core::DragPayload,
}

/// What a window event says about the pointer, which is all the carrying
/// needs to know.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PointerNews {
    Moved,
    Released,
    Nothing,
}

/// Every window of the process and what they share: the event loop's
/// handler state.
struct Desktop {
    windows: HashMap<WindowKey, Application>,
    pending: Vec<Pending>,
    /// Inspector window → inspected window.
    inspectors: HashMap<WindowKey, InspectorLink>,
    /// Native modal dialog → owner window blocked while it is open.
    modals: HashMap<WindowKey, WindowKey>,
    resumed: bool,
    opened: bool,
    proxy: EventLoopProxy<UserEvent>,
    wake: WakeHandle,
    next: Arc<AtomicU64>,
    graphics: GraphicsOptions,
    /// A drag being carried from the window it started in to another of this
    /// application's windows.
    crossing: Option<Crossing>,
    /// The window that last took the keyboard, for menus and tray icons,
    /// which belong to the application rather than to a window.
    focused: Option<WindowKey>,
    clipboard: Rc<RefCell<input::HostClipboard>>,
    error: Option<RunError>,
    /// The application's windows, when `run` runs one.
    hosting: Option<Box<dyn Hosting>>,
    /// Application window → the window it is shown in.
    app_windows: HashMap<AppWindow, WindowKey>,
}

impl WindowState {
    fn sharing(window: Arc<Window>, source: &Self) -> Result<Self> {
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
            return Self::cpu(window, context.clone(), Some(source.renderer.clone()));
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
        surface.configure(device, &config);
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
        })
    }
}

impl Desktop {
    /// Carries a drag that has left its window over the application's other
    /// windows, and finishes it when the button comes up. Called after the
    /// window's own handling, so the source has already seen the event.
    fn carry_drag(&mut self, key: WindowKey, news: PointerNews) {
        let escaped = self
            .windows
            .get_mut(&key)
            .is_some_and(|app| std::mem::take(&mut app.drag_escaped));
        let Some(at) = self.windows.get(&key).and_then(Application::screen_pointer) else {
            return;
        };
        if self.crossing.is_none() {
            // Nothing starts unless another window is actually under it.
            if !escaped || self.window_at(at, Some(key)).is_none() {
                return;
            }
            let Some(payload) = self
                .windows
                .get_mut(&key)
                .and_then(|app| app.context.export_drag())
            else {
                return;
            };
            self.crossing = Some(Crossing {
                source: key,
                over: None,
                payload,
            });
        }
        let Some(mut crossing) = self.crossing.take() else {
            return;
        };
        match news {
            PointerNews::Moved => {
                let target = self.window_at(at, None);
                if target != crossing.over {
                    if let Some(old) = crossing.over
                        && let Some(app) = self.windows.get_mut(&old)
                    {
                        app.context.withdraw_drag();
                        app.request_redraw();
                    }
                    if let Some(new) = target
                        && let Some(app) = self.windows.get_mut(&new)
                        && let Some(local) = app.local_pointer(at)
                    {
                        app.context.adopt_drag(crossing.payload.clone(), local);
                        app.request_redraw();
                    }
                    crossing.over = target;
                } else if let Some(over) = target.filter(|over| *over != key)
                    && let Some(app) = self.windows.get_mut(&over)
                    && let Some(local) = app.local_pointer(at)
                {
                    // A window the pointer is merely over has no events of
                    // its own while another holds the pointer, so its moves
                    // come from here. The source window moved itself.
                    app.input(Event::pointer_moved(local));
                }
                self.crossing = Some(crossing);
            }
            PointerNews::Released => {
                let mut dropped = false;
                if let Some(over) = crossing.over
                    && let Some(app) = self.windows.get_mut(&over)
                    && let Some(local) = app.local_pointer(at)
                {
                    dropped = app.context.accepts_drop(local, &crossing.payload);
                    app.input(Event::pointer_up());
                }
                if let Some(source) = self.windows.get_mut(&crossing.source) {
                    source.context.finish_exported_drag(if dropped {
                        glassmere_core::DragOutcome::Dropped
                    } else {
                        glassmere_core::DragOutcome::Cancelled
                    });
                    source.request_redraw();
                }
            }
            PointerNews::Nothing => self.crossing = Some(crossing),
        }
    }

    /// Which window that point on the desktop is inside. Overlapping windows
    /// are not ordered here, so the first match wins.
    fn window_at(&self, at: (f64, f64), except: Option<WindowKey>) -> Option<WindowKey> {
        self.windows
            .iter()
            .filter(|(key, _)| Some(**key) != except)
            .find(|(_, app)| app.covers(at))
            .map(|(key, _)| *key)
    }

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

    fn new(
        proxy: EventLoopProxy<UserEvent>,
        wake: WakeHandle,
        next: Arc<AtomicU64>,
        graphics: GraphicsOptions,
    ) -> Self {
        Self {
            windows: HashMap::new(),
            pending: Vec::new(),
            inspectors: HashMap::new(),
            modals: HashMap::new(),
            resumed: false,
            opened: false,
            proxy,
            wake,
            next,
            graphics,
            crossing: None,
            focused: None,
            clipboard: Rc::new(RefCell::new(input::HostClipboard::default())),
            error: None,
            hosting: None,
            app_windows: HashMap::new(),
        }
    }

    fn allocate_key(&self) -> WindowKey {
        WindowKey(self.next.fetch_add(1, Ordering::AcqRel))
    }

    fn attach(
        &self,
        event_loop: &ActiveEventLoop,
        options: &AppOptions,
        owner: Option<WindowKey>,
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
        // A window with the system's frame waits for its first frame: its
        // view may place a title bar of its own.
        if !options.decorations {
            state.window.set_visible(true);
        }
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
        // A device that was lost is not shared: the window makes its own.
        if let Some(source) = self
            .windows
            .values()
            .find_map(|app| app.state.as_ref().filter(|state| !state.gpu_lost()))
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

    fn open(
        &mut self,
        event_loop: &ActiveEventLoop,
        key: WindowKey,
        mut options: AppOptions,
        view: View,
        owner: Option<WindowKey>,
    ) -> bool {
        options.graphics = self.graphics.clone();
        let owner = owner.filter(|owner| self.windows.contains_key(owner));
        match self.attach(event_loop, &options, owner) {
            Ok(state) => {
                let mut app = Application::new(
                    options,
                    view,
                    state,
                    self.clipboard.clone(),
                    self.wake.clone(),
                );
                if let ThemeChoice::Fixed(theme) = &app.options.theme {
                    app.context.set_theme(theme.clone());
                } else {
                    let theme = app.state.as_ref().and_then(|state| state.window.theme());
                    app.system_theme(theme);
                }
                app.contrast.take(&mut app.context);
                // The new window opens at the zoom its owner, or else any
                // window, has, so its first frame is not laid out at 100%.
                let zoom = owner
                    .and_then(|owner| self.windows.get(&owner))
                    .or_else(|| self.windows.values().next())
                    .map(|window| window.context.zoom());
                if let Some(zoom) = zoom {
                    app.context.set_zoom(zoom);
                    if let Some(state) = &mut app.state {
                        state.zoom = f64::from(app.context.zoom());
                    }
                }
                if let Err(error) = app.load_stylesheet() {
                    self.window_failed(event_loop, key, RunError::Stylesheet(error));
                    return false;
                }
                // GLASSMERE_INSPECT opens the inspector immediately, for smoke
                // runs and for tools without keyboard focus.
                app.inspector_requested =
                    app.options.devtools && std::env::var_os("GLASSMERE_INSPECT").is_some();
                if app.options.decorations {
                    app.show_settled(event_loop);
                    if let Some(error) = app.error.take() {
                        self.window_failed(event_loop, key, error);
                        return false;
                    }
                }
                self.windows.insert(key, app);
                if let Some(owner) = owner {
                    self.modals.insert(key, owner);
                }
                self.opened = true;
                true
            }
            Err(error) => {
                self.window_failed(event_loop, key, error);
                false
            }
        }
    }

    /// A window failed to open or to draw a frame. The main window's error
    /// ends the application; another window is closed alone, and the
    /// application hears of it as of any window closed from outside.
    fn window_failed(&mut self, event_loop: &ActiveEventLoop, key: WindowKey, error: RunError) {
        if ends_application(&mut self.error, key, error) {
            event_loop.exit();
        } else if let Some(app) = self.windows.get_mut(&key) {
            app.close_requested = true;
        }
    }

    fn finish(&mut self, event_loop: &ActiveEventLoop) {
        self.apply_app_requests(event_loop);
        let failed: Vec<_> = self
            .windows
            .iter_mut()
            .filter_map(|(key, app)| app.error.take().map(|error| (*key, error)))
            .collect();
        for (key, error) in failed {
            self.window_failed(event_loop, key, error);
        }
        self.ask_to_close();
        for app in self.windows.values().filter(|app| app.close_requested) {
            app.remember_window();
        }
        self.windows.retain(|_, app| !app.close_requested);
        // A closed owner takes its native dialogs with it; a closed dialog
        // unblocks its owner.
        let orphaned: Vec<_> = self
            .modals
            .iter()
            .filter(|(_, owner)| !self.windows.contains_key(owner))
            .map(|(dialog, _)| *dialog)
            .collect();
        for dialog in orphaned {
            self.windows.remove(&dialog);
        }
        self.modals
            .retain(|dialog, _| self.windows.contains_key(dialog));
        self.sync_app_windows();
        // The app's answer to a window it was told is gone.
        self.apply_app_requests(event_loop);
        self.sync_inspectors(event_loop);
        // An application stops when its first window closes.
        let main_closed = self.hosting.is_some() && !self.app_windows.contains_key(&MAIN);
        if self.opened && (self.windows.is_empty() || main_closed) {
            event_loop.exit();
        }
        self.wake_due_windows();
        self.schedule(event_loop);
    }

    /// Asks the application about each window the user or the OS asked to
    /// close; one it keeps open stays. A window that is not the application's
    /// own, such as an inspector, goes without asking.
    fn ask_to_close(&mut self) {
        for (key, app) in self.windows.iter_mut().filter(|(_, app)| app.close_asked) {
            app.close_asked = false;
            if app.close_requested {
                continue;
            }
            let window = self.app_windows.iter().find(|(_, k)| *k == key);
            app.close_requested |= match (self.hosting.as_mut(), window) {
                (Some(hosting), Some((window, _))) => hosting.close_requested(*window),
                _ => true,
            };
        }
    }

    /// A later start handed itself over: the main window comes to the front,
    /// out of the taskbar if it was minimized, and the application is told.
    fn launched_again(&mut self, arrival: crate::instance::Arrival) {
        let main = self.app_windows.get(&MAIN).copied().unwrap_or(MAIN_KEY);
        if let Some(state) = self.windows.get(&main).and_then(|app| app.state.as_ref()) {
            state.window.set_minimized(false);
            state.window.focus_window();
        }
        if let Some(hosting) = self.hosting.as_mut() {
            hosting.launched_again(glassmere_core::Launch::new(arrival.args, arrival.directory));
        }
    }

    /// Carries out what `update` asked for: the windows it closes, then the
    /// windows it opens.
    fn apply_app_requests(&mut self, event_loop: &ActiveEventLoop) {
        let Some(hosting) = self.hosting.as_mut() else {
            return;
        };
        let (opened, closed) = hosting.take_requests();
        for window in closed {
            if let Some(key) = self.app_windows.remove(&window) {
                // Where it was is saved as when the user closes it; a window
                // removed here is gone before `exiting` could save it.
                if let Some(app) = self.windows.remove(&key) {
                    app.remember_window();
                }
                if let Some(hosting) = self.hosting.as_mut() {
                    hosting.closed(window, true);
                }
            }
        }
        for (window, request) in opened {
            let key = self.allocate_key();
            let owner = request
                .modal_owner
                .and_then(|owner| self.app_windows.get(&owner).copied());
            let main = self
                .app_windows
                .get(&MAIN)
                .and_then(|key| self.windows.get(key))
                .map(|app| &app.options);
            let options = match main {
                Some(main) => window_options(main, request),
                None => AppOptions {
                    placement: requested_placement(&request),
                    title: request.title,
                    size: request.size.unwrap_or(AppOptions::default().size),
                    ..AppOptions::default()
                },
            };
            let Some(view) = self
                .hosting
                .as_ref()
                .map(|hosting| hosting.open_view(window))
            else {
                return;
            };
            if self.open(event_loop, key, options, view, owner) {
                self.app_windows.insert(window, key);
            } else if let Some(hosting) = self.hosting.as_mut() {
                hosting.closed(window, false);
            }
        }
    }

    /// Tells the application about the windows that are gone, however they
    /// went: closed by the user, by `update`, or with their owner.
    fn sync_app_windows(&mut self) {
        let gone: Vec<AppWindow> = self
            .app_windows
            .iter()
            .filter(|(_, key)| !self.windows.contains_key(key))
            .map(|(window, _)| *window)
            .collect();
        for window in gone {
            self.app_windows.remove(&window);
            if let Some(hosting) = self.hosting.as_mut() {
                hosting.closed(window, false);
            }
        }
    }

    /// Asks each window whose view a batch made due for a frame of its own.
    fn wake_due_windows(&self) {
        let Some(hosting) = &self.hosting else {
            return;
        };
        for window in hosting.due() {
            if let Some(app) = self
                .app_windows
                .get(&window)
                .and_then(|key| self.windows.get(key))
            {
                app.request_redraw();
            }
        }
    }

    /// Sleeps until the earliest window deadline (tooltips, stylesheet polling,
    /// surface retries), or indefinitely when nothing is pending.
    fn schedule(&self, event_loop: &ActiveEventLoop) {
        let next = self
            .windows
            .values()
            .filter_map(Application::deadline)
            .min();
        event_loop.set_control_flow(match next {
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        });
    }

    fn inspector_of(&self, target: WindowKey) -> Option<WindowKey> {
        self.inspectors
            .iter()
            .find(|(_, link)| link.target == target)
            .map(|(key, _)| *key)
    }

    fn sync_inspectors(&mut self, event_loop: &ActiveEventLoop) {
        // A closed inspector window releases its target's overlay.
        let closed: Vec<_> = self
            .inspectors
            .keys()
            .filter(|key| !self.windows.contains_key(key))
            .copied()
            .collect();
        for key in closed {
            let link = self.inspectors.remove(&key).unwrap();
            if let Some(target) = self.windows.get_mut(&link.target) {
                target.set_overlay(Vec::new());
            }
        }
        // An inspector does not outlive its target.
        let orphaned: Vec<_> = self
            .inspectors
            .iter()
            .filter(|(_, link)| !self.windows.contains_key(&link.target))
            .map(|(key, _)| *key)
            .collect();
        for key in orphaned {
            self.inspectors.remove(&key);
            self.windows.remove(&key);
        }
        let requested: Vec<_> = self
            .windows
            .iter_mut()
            .filter_map(|(key, app)| std::mem::take(&mut app.inspector_requested).then_some(*key))
            .collect();
        for target in requested {
            if self.inspectors.contains_key(&target) {
                continue;
            }
            match self.inspector_of(target) {
                Some(existing) => {
                    if let Some(state) = self
                        .windows
                        .get(&existing)
                        .and_then(|app| app.state.as_ref())
                    {
                        state.window.focus_window();
                    }
                }
                None => self.open_inspector(event_loop, target),
            }
        }
    }

    fn open_inspector(&mut self, event_loop: &ActiveEventLoop, target: WindowKey) {
        let Some(app) = self.windows.get(&target) else {
            return;
        };
        let options = AppOptions {
            title: format!("Inspector · {}", app.options.title),
            size: Size::new(760.0, 820.0),
            frame_limit: app.options.frame_limit,
            devtools: false,
            ..AppOptions::default()
        };
        let shared = Rc::new(RefCell::new(InspectorShared {
            inspector: Inspector::default(),
            model: InspectorModel::default(),
            response: InspectorResponse::default(),
        }));
        let view: View = Box::new(InspectorView {
            app: InspectorApp {
                shared: shared.clone(),
            },
            driver: AppDriver::new(|| true),
            pacing: Pacing::default(),
        });
        let key = self.allocate_key();
        if self.open(event_loop, key, options, view, None) {
            self.inspectors
                .insert(key, InspectorLink { target, shared });
            self.refresh_inspector(key);
        }
    }

    /// Copies the target's current tree and history before the inspector declares.
    fn refresh_inspector(&self, key: WindowKey) {
        let Some(link) = self.inspectors.get(&key) else {
            return;
        };
        let (Some(target), Some(own)) = (self.windows.get(&link.target), self.windows.get(&key))
        else {
            return;
        };
        let mut shared = link.shared.borrow_mut();
        let export = shared.model.export.take();
        let viewport = shared.model.viewport;
        shared.model = InspectorModel::capture(
            &target.context,
            &target.options.title,
            target.logical_size,
            &target.recorder,
        );
        shared.model.viewport = if own.logical_size.width > 0.0 {
            own.logical_size
        } else {
            viewport
        };
        shared.model.export = export;
        let shared = &mut *shared;
        shared.inspector.sync(&shared.model);
    }

    /// Applies the inspector's overlay and requests to its target after it declared.
    fn apply_inspector(&mut self, key: WindowKey) {
        let Some(link) = self.inspectors.get(&key) else {
            return;
        };
        let target_key = link.target;
        let (overlay, response) = {
            let mut shared = link.shared.borrow_mut();
            let overlay = shared.inspector.overlay(&shared.model);
            (overlay, std::mem::take(&mut shared.response))
        };
        let Some(target) = self.windows.get_mut(&target_key) else {
            return;
        };
        target.set_overlay(overlay);
        if let Some(id) = response.focus
            && target.context.action(id, glassmere_core::Action::Focus)
        {
            target.request_redraw();
        }
        if response.export_csv {
            let path = std::env::current_dir()
                .unwrap_or_default()
                .join(format!("glassmere-frames-{}.csv", target_key.0));
            let written = match std::fs::write(&path, target.recorder.csv()) {
                Ok(()) => ExportStatus::Written(path),
                Err(error) => ExportStatus::Failed(error.to_string()),
            };
            link.shared.borrow_mut().model.export = Some(written);
            if let Some(state) = self.windows.get(&key).and_then(|app| app.state.as_ref()) {
                state.window.request_redraw();
            }
        }
    }

    fn window_key(&self, id: WindowId) -> Option<WindowKey> {
        self.windows.iter().find_map(|(key, app)| {
            app.state
                .as_ref()
                .is_some_and(|state| state.window.id() == id)
                .then_some(*key)
        })
    }
}

impl ApplicationHandler<UserEvent> for Desktop {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.resumed = true;
        for Pending {
            key,
            options,
            view,
            owner,
        } in std::mem::take(&mut self.pending)
        {
            if !self.open(event_loop, key, options, view, owner) {
                return;
            }
        }
        let restore: Vec<_> = self
            .windows
            .iter()
            .filter(|(_, app)| app.state.is_none())
            .map(|(key, app)| (*key, app.options.clone()))
            .collect();
        for (key, options) in restore {
            match self.attach(event_loop, &options, None) {
                Ok(state) => self.windows.get_mut(&key).unwrap().state = Some(state),
                Err(error) => {
                    self.window_failed(event_loop, key, error);
                    if key == MAIN_KEY {
                        return;
                    }
                }
            }
        }
        self.finish(event_loop);
    }
    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.resumed = false;
        for app in self.windows.values_mut() {
            app.suspended();
        }
    }
    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Wake => {
                self.wake.acknowledge();
                for app in self.windows.values() {
                    app.request_redraw();
                }
            }
            UserEvent::Launched(arrival) => self.launched_again(arrival),
            UserEvent::Accessibility(event) => {
                if let Some(key) = self.window_key(event.window_id) {
                    self.windows
                        .get_mut(&key)
                        .unwrap()
                        .accessibility(event_loop, event);
                }
            }
        }
        self.finish(event_loop);
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(key) = self.window_key(id) else {
            return;
        };
        let redraw = matches!(event, WindowEvent::RedrawRequested);
        // An owner with an open native modal ignores input and yields focus.
        if let Some(dialog) = self
            .modals
            .iter()
            .find(|(_, owner)| **owner == key)
            .map(|(dialog, _)| *dialog)
        {
            match &event {
                WindowEvent::Focused(true) => {
                    if let Some(state) =
                        self.windows.get(&dialog).and_then(|app| app.state.as_ref())
                    {
                        state.window.focus_window();
                    }
                }
                WindowEvent::CursorMoved { .. }
                | WindowEvent::CursorLeft { .. }
                | WindowEvent::MouseInput { .. }
                | WindowEvent::MouseWheel { .. }
                | WindowEvent::Touch(_)
                | WindowEvent::PinchGesture { .. }
                | WindowEvent::RotationGesture { .. }
                | WindowEvent::KeyboardInput { .. }
                | WindowEvent::ModifiersChanged(_)
                | WindowEvent::Ime(_)
                | WindowEvent::DroppedFile(_) => return,
                _ => {}
            }
        }
        if redraw && self.inspectors.contains_key(&key) {
            self.refresh_inspector(key);
        }
        let (profile_gpu, inspected) = (
            !self.inspectors.is_empty(),
            self.inspector_of(key).is_some(),
        );
        let app = self.windows.get_mut(&key).unwrap();
        (app.profile_gpu, app.inspected) = (profile_gpu, inspected);
        if matches!(event, WindowEvent::Focused(true)) {
            self.focused = Some(key);
            let reduced_motion = app.options.reduced_motion;
            crate::reduced_motion::probe_system_motion(&self.wake, reduced_motion);
            crate::high_contrast::probe_system_contrast(&self.wake);
            if app.options.follow_system_text_size {
                crate::system_motion::refresh_text(&self.wake);
            }
        }
        let news = match &event {
            WindowEvent::CursorMoved { .. } => PointerNews::Moved,
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Released,
                button: winit::event::MouseButton::Left,
                ..
            } => PointerNews::Released,
            _ => PointerNews::Nothing,
        };
        app.window_event(event_loop, event);
        self.carry_drag(key, news);
        if redraw {
            if self.inspectors.contains_key(&key) {
                self.apply_inspector(key);
            } else if let Some(inspector) = self.inspector_of(key)
                && let Some(app) = self.windows.get(&inspector)
            {
                app.request_redraw();
            }
        }
        self.finish(event_loop);
    }
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        for app in self.windows.values_mut() {
            app.new_events(cause);
        }
        if self.windows.values().any(Application::closing) {
            // A development restart asked the window to stop.
            self.finish(event_loop);
        } else if matches!(cause, StartCause::ResumeTimeReached { .. }) {
            self.schedule(event_loop);
        }
    }
    /// Between frames: what the declarations asked the desktop for, and
    /// what the desktop's own menus have to say back.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        for app in self.windows.values_mut() {
            app.platform_requests();
        }
        // A window a view closed here, as a title bar's close button does,
        // would otherwise stay open until some other event came.
        if self.windows.values().any(Application::closing) {
            self.finish(event_loop);
        }
        for id in crate::platform::chosen_commands() {
            for app in self.windows.values_mut() {
                app.native_command_chosen(&id);
            }
            // A menu belongs to the application, so the command goes to the
            // window that has the keyboard, or to the first one.
            let target = self
                .focused
                .filter(|key| self.windows.contains_key(key))
                .or_else(|| self.windows.keys().copied().next());
            if let Some(app) = target.and_then(|key| self.windows.get_mut(&key)) {
                app.input(Event::Command(id));
                app.request_redraw();
            }
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        // A window still open when the application ends some other way than
        // by closing it, such as an error in another window.
        for app in self.windows.values() {
            app.remember_window();
        }
        // The application's own end comes after its last window.
        self.windows.clear();
        if let Some(hosting) = self.hosting.as_mut() {
            hosting.exiting();
        }
        self.wake.close();
    }
}

#[cfg(test)]
mod tests;
