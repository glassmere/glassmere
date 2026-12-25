//! The event loop and the windows it owns. `Desktop` is the winit
//! application handler: it opens and closes windows, routes each event to
//! the `Application` of its window, and does what concerns more than one of
//! them: the windows an `App` opens from `update`, native modal dialogs,
//! inspector windows and drags carried from one window to another.
//!
//! The submodules hold what each of those is made of: `hosting` the application
//! run with `run`, `inspector` the inspector's window, `drag` a drag carried
//! between windows, `attach` the making of a window and `upgrade` the move of
//! an adaptive application to the GPU.

mod attach;
mod drag;
mod hosting;
mod inspector;
mod startup_show;
mod upgrade;

pub(crate) use hosting::run_app;

use crate::{
    AppOptions, Declare, Placement, Result, RunError, ThemeChoice,
    application::Application,
    diagnostics,
    graphics::GraphicsOptions,
    input,
    wakeup::{UserEvent, WakeHandle},
};
use drag::{Crossing, PointerNews};
use glassmere_core::Event;
use hosting::Hosting;
use inspector::InspectorLink;
use startup_show::StartupShow;
use std::{cell::RefCell, rc::Rc, sync::Arc};
use upgrade::Upgrade;
use winit::{
    application::ApplicationHandler,
    event::{StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::WindowId,
};
// A window of an application, as `Effects::open_window` names it.
use glassmere_core::WindowId as AppWindow;
use std::{
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
};

pub(crate) type View = Box<dyn Declare>;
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
    #[cfg(unix)]
    crate::shutdown::end_on_signals(proxy.clone());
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

/// Closes the dialogs whose owner is gone, and forgets the dialogs that are.
fn close_orphans<W>(
    windows: &mut HashMap<WindowKey, W>,
    modals: &mut HashMap<WindowKey, WindowKey>,
) {
    // One at a time: closing a dialog orphans the dialogs it owns.
    loop {
        modals.retain(|dialog, _| windows.contains_key(dialog));
        let Some(dialog) = modals
            .iter()
            .find(|(_, owner)| !windows.contains_key(owner))
            .map(|(dialog, _)| *dialog)
        else {
            break;
        };
        windows.remove(&dialog);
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

/// A window asked for before the event loop resumed, when windows can first
/// be created.
struct Pending {
    key: WindowKey,
    options: AppOptions,
    view: View,
    owner: Option<WindowKey>,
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
    /// An adaptive application's device, see `upgrade`.
    upgrade: Upgrade,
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

impl Desktop {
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
            upgrade: Upgrade::Unneeded,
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
        // What the program that started this one asked of how the first window
        // is shown; the windows the application opens later are not what it
        // asked about.
        let startup = if self.opened {
            StartupShow::default()
        } else {
            StartupShow::requested()
        };
        match self.attach(event_loop, &options, owner, startup) {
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
                app.show_settled(event_loop);
                if let Some(error) = app.error.take() {
                    self.window_failed(event_loop, key, error);
                    return false;
                }
                // Shown by now.
                if startup.minimized
                    && let Some(state) = &app.state
                {
                    state.window.set_minimized(true);
                }
                self.windows.insert(key, app);
                if let Some(owner) = owner {
                    self.modals.insert(key, owner);
                    // The owner hears no pointer until the modal closes, so
                    // what was under the pointer is not left looking hovered.
                    if let Some(owner) = self.windows.get_mut(&owner) {
                        owner.pointer_left();
                    }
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
        close_orphans(&mut self.windows, &mut self.modals);
        self.sync_app_windows();
        // The app's answer to a window it was told is gone, which may close
        // the owner of another dialog.
        self.apply_app_requests(event_loop);
        close_orphans(&mut self.windows, &mut self.modals);
        self.sync_app_windows();
        self.sync_inspectors(event_loop);
        self.follow_upgrade(event_loop);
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
        let main = self.main_key();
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

    /// Whether a native modal dialog or a file dialog is open over this window.
    fn blocked(&self, key: WindowKey) -> bool {
        self.modals.values().any(|owner| *owner == key)
            || self
                .windows
                .get(&key)
                .is_some_and(Application::choosing_files)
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
            match self.attach(event_loop, &options, None, StartupShow::default()) {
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
            // Not asked about, as an error ending the loop is not: `exiting`
            // drops the windows and tells the application.
            #[cfg(unix)]
            UserEvent::Terminate => {
                event_loop.exit();
                return;
            }
            UserEvent::Accessibility(event) => {
                // Reading a blocked owner is fine; acting on it is input.
                let action = matches!(
                    event.window_event,
                    accesskit_winit::WindowEvent::ActionRequested(_)
                );
                if let Some(key) = self.window_key(event.window_id)
                    && !(action && self.blocked(key))
                {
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
        for (key, app) in &mut self.windows {
            #[cfg(windows)]
            {
                app.blocked =
                    self.modals.values().any(|owner| owner == key) || app.choosing_files();
            }
            #[cfg(not(windows))]
            let _ = key;
            // Not in the `Moved` handler: Windows sends it before the window
            // counts as maximized, and here the two agree.
            app.track_window();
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
        // After the commands above, which may be what a minimized window has
        // to hear.
        let mut turned = false;
        for app in self.windows.values_mut() {
            if app.undrawn_turn() {
                app.platform_requests();
                turned = true;
            }
        }
        if turned {
            self.finish(event_loop);
        } else {
            // A redraw asked for above has to be waited for.
            self.schedule(event_loop);
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        // A window still open when the application ends some other way than
        // by closing it, such as an error in another window.
        for app in self.windows.values() {
            app.remember_window();
        }
        if let Upgrade::Making(making) = std::mem::replace(&mut self.upgrade, Upgrade::Over) {
            making.wait();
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
