//! One window of the application: its state, how it is made, and the files
//! and timers it follows between frames. What it does with the platform, a
//! frame and an event is in the submodules.

mod events;
mod recovery;
mod redraw;
mod requests;

pub(crate) use events::modifiers_of;
pub(crate) use recovery::{equip, set_up_gpu};
#[cfg(windows)]
pub(crate) use requests::frame_shadow;

use crate::{
    AppOptions, RunError, ThemeChoice, desktop, hot, images, input, platform,
    reduced_motion::{apply_system_motion, probe_system_motion},
    wakeup::WakeHandle,
    window::WindowState,
};
use glassmere_core::{Context, Theme};
use glassmere_devtools::Recorder;
use glassmere_scene::{Point, Primitive, Size};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};
use winit::keyboard::ModifiersState;

pub(crate) struct Application {
    pub(crate) options: AppOptions,
    view: desktop::View,
    pub(crate) context: Context,
    /// The platform's menu, kept alive while it is shown. It comes before the
    /// window, which drops after it, so that a menu bar is detached from a
    /// window that is still there.
    menu: Option<platform::NativeMenu>,
    /// The menu the view declared with `Ui::set_menu`, and whether the
    /// platform's menu bar was tried for it.
    declared_menu: Option<glassmere_core::Menu>,
    menu_attempted: bool,
    /// The system's title bar was turned off because the view placed one of
    /// its own.
    frameless: bool,
    /// The client size a Wayland window kept when its frame went off, until
    /// the compositor answers that with another size.
    frame_kept: Option<winit::dpi::LogicalSize<u32>>,
    pub(crate) state: Option<WindowState>,
    /// Wakes the event loop from any thread. A graphics device that is lost
    /// uses it to ask every window for a frame.
    wake: WakeHandle,
    pub(crate) modifiers: ModifiersState,
    /// The key whose press a command took, while its repeats are dropped.
    pub(crate) shortcut_held: Option<winit::keyboard::PhysicalKey>,
    pub(crate) error: Option<RunError>,
    frames: u64,
    accessibility_requested: bool,
    pub(crate) clipboard: Rc<RefCell<input::HostClipboard>>,
    restore_focus: Option<glassmere_core::NodeId>,
    pub(crate) close_requested: bool,
    /// The user or the OS asked to close the window, and the application has
    /// not been asked yet: `close_requested` follows its answer.
    pub(crate) close_asked: bool,
    /// Where the window last was while it was neither maximized nor
    /// minimized, for `AppOptions::window_state`: what it returns to when it
    /// leaves the maximized state.
    normal_window: Option<crate::window_memory::Remembered>,
    pointer: Point,
    /// Whether the pointer is in this window: set when winit reports a
    /// position inside it, cleared when winit says the pointer left. The
    /// desktop reads it to say which screen the pointer is on.
    pub(crate) pointer_inside: bool,
    pub(crate) logical_size: Size,
    pub(crate) recorder: Recorder,
    pub(crate) inspector_requested: bool,
    /// Inspector decorations painted after the scene, in logical coordinates.
    overlay: Vec<Primitive>,
    overlay_dirty: bool,
    poller: hot::Poller,
    images: images::ImageFiles,
    schedule: hot::Schedule,
    /// The development runner may ask this process to stop.
    runner: bool,
    /// The development runner asked this process to stop.
    hot_stopping: bool,
    retry_pending: bool,
    /// When a window whose presentation does not wait for the display
    /// draws its next animation frame.
    frame_due: Option<Instant>,
    /// The view is to declare without a redraw; see `undrawn_turn`.
    turn_due: Cell<bool>,
    /// Since when a redraw has been asked for and not given.
    redraw_asked: Cell<Option<Instant>>,
    /// Framework diagnostics already printed.
    diagnostics_seen: usize,
    /// A drag that was handed to the operating system and has not ended.
    os_drag: Option<std::sync::mpsc::Receiver<glassmere_core::DragOutcome>>,
    /// Where the paths chosen in an open file dialog arrive.
    file_dialog: Option<std::sync::mpsc::Receiver<Vec<std::path::PathBuf>>>,
    /// An in-app drag has left this window and the platform would not carry
    /// it. The desktop decides whether another of its windows is under the
    /// pointer.
    pub(crate) drag_escaped: bool,
    /// Font families already reported as missing, so each is said once.
    families_seen: std::collections::HashSet<String>,
    /// The system's answer this window last took, see `system_motion`.
    motion_seen: usize,
    /// The generation of the system's text size this window last took.
    pub(crate) text_seen: usize,
    /// Whether this window follows the system's text size: the option, and
    /// not on X11, where the desktop already counts it into the scale factor.
    pub(crate) text_follows: bool,
    /// The system's text size as this window follows it: 1.0 when
    /// `AppOptions::follow_system_text_size` is off or the system has none.
    pub(crate) system_text: f64,
    /// The system's high-contrast setting as this window took it.
    pub(crate) contrast: crate::high_contrast::Contrast,
    /// The platform's tray icon, kept alive while it is shown.
    tray: Option<platform::NativeTray>,
    /// The tray the view declared last, to install again after a native
    /// check item was chosen.
    declared_tray: Option<glassmere_core::Tray>,
    /// Where Windows is told the application's own maximize button is, so
    /// that it offers its snap layouts over it.
    #[cfg(windows)]
    caption: Option<glassmere_win32::Caption>,
    /// Some inspector is open, so the shared renderer profiles its frames.
    pub(crate) profile_gpu: bool,
    /// An inspector is looking at this window.
    pub(crate) inspected: bool,
    /// Whether a native modal dialog is open over the window.
    #[cfg(windows)]
    pub(crate) blocked: bool,
    started: Instant,
}

/// Hides the window before the fields go, its surface first among them. winit
/// destroys a window a moment after its handle is dropped, and Windows would
/// show it blank until then. A hidden window also gets the fade that Windows
/// gives one that closes.
#[cfg(windows)]
impl Drop for Application {
    fn drop(&mut self) {
        if let Some(state) = &self.state {
            state.window.set_visible(false);
        }
    }
}

/// How long a redraw is waited for before the view declares without one.
/// Wayland gives none to a surface that is not shown.
pub(crate) const UNDRAWN_AFTER: Duration = Duration::from_millis(100);

/// When a window next has to run for its timers or for a redraw it asked
/// for at `asked` and was not given.
pub(crate) fn wake_deadline(wake: Option<Instant>, asked: Option<Instant>) -> Option<Instant> {
    // A timer stays due until a frame runs, so while one is awaited only the
    // end of the wait for it counts.
    asked.map_or(wake, |at| Some(at + UNDRAWN_AFTER))
}

impl Application {
    pub(crate) fn new(
        options: AppOptions,
        view: desktop::View,
        state: WindowState,
        clipboard: Rc<RefCell<input::HostClipboard>>,
        wake: WakeHandle,
    ) -> Self {
        let mut context = Context::new();
        context.set_opened_files(opened_files());
        let mut motion_seen = 0;
        apply_system_motion(&mut context, &mut motion_seen, options.reduced_motion);
        // A window that follows the system does not wait for its first focus
        // when the probe at startup was skipped; the limit on probes keeps
        // this from repeating.
        probe_system_motion(&wake, options.reduced_motion);
        context.set_caret_movement(options.caret_movement);
        context.set_pressable_cursor(options.pressable_cursor);
        context.set_direction(options.direction.resolve());
        context.set_window_title(&options.title);
        // `ToastSender::send` from any thread wakes the loop; the next frame shows the toast.
        let toast_wake = wake.clone();
        context.set_toast_wake(move || {
            toast_wake.wake();
        });
        let mut application = Self {
            options,
            view,
            context,
            menu: None,
            declared_menu: None,
            menu_attempted: false,
            frameless: false,
            frame_kept: None,
            state: Some(state),
            wake: wake.clone(),
            modifiers: ModifiersState::empty(),
            shortcut_held: None,
            error: None,
            frames: 0,
            accessibility_requested: false,
            clipboard,
            restore_focus: None,
            close_requested: false,
            close_asked: false,
            normal_window: None,
            pointer: Point::default(),
            pointer_inside: false,
            logical_size: Size::default(),
            recorder: Recorder::new(256),
            inspector_requested: false,
            overlay: Vec::new(),
            overlay_dirty: false,
            poller: hot::Poller::default(),
            images: images::ImageFiles::new(wake),
            schedule: hot::Schedule::new(Instant::now()),
            runner: hot::watching(),
            hot_stopping: false,
            retry_pending: false,
            frame_due: None,
            turn_due: Cell::new(false),
            redraw_asked: Cell::new(None),
            diagnostics_seen: 0,
            os_drag: None,
            file_dialog: None,
            drag_escaped: false,
            families_seen: std::collections::HashSet::new(),
            motion_seen,
            text_seen: 0,
            text_follows: false,
            system_text: 1.0,
            contrast: crate::high_contrast::Contrast::default(),
            tray: None,
            declared_tray: None,
            #[cfg(windows)]
            caption: None,
            profile_gpu: false,
            inspected: false,
            #[cfg(windows)]
            blocked: false,
            started: Instant::now(),
        };
        application.text_follows = application.options.follow_system_text_size
            && !application
                .state
                .as_ref()
                .is_some_and(|state| on_x11(&state.window));
        // Before any event: they are read at the scale the window draws at.
        // On Linux the answer comes from the probe started with the event
        // loop, which has normally answered by now; if not, the window grows
        // when it does.
        application.take_system_text();
        if let Some(state) = &mut application.state {
            state.text_scale = application.system_text;
        }
        application
    }

    /// Takes the system's text size as it is known now, which the view
    /// follows as a browser does: everything drawn grows with it, so that
    /// text still fits the boxes made for it. On Windows that is asking the
    /// registry, so it is done when a window opens and gains focus and not
    /// in every frame.
    pub(crate) fn take_system_text(&mut self) {
        (self.text_seen, self.system_text) = system_text(self.text_follows);
    }

    /// Takes the system's text size when the background probe found a new
    /// one since this window last took it.
    pub(crate) fn follow_system_text(&mut self) {
        if crate::system_motion::text_generation() != self.text_seen {
            self.take_system_text();
        }
    }

    pub(crate) fn sync_clock(&mut self) {
        self.context.set_now(self.started.elapsed());
    }

    /// The earliest moment this window needs the loop to wake without input.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        let now = Instant::now();
        let wake = self
            .context
            .next_wake()
            .and_then(|at| clock_instant(self.started, at));
        let (files, rest) = self.follows();
        let files = files.then(|| {
            let settle = self.poller.settle_deadline(self.followed_paths());
            self.schedule.files_next(now, settle)
        });
        let rest = rest.then(|| self.schedule.rest_next());
        let retry = self.retry_pending.then(|| now + Duration::from_millis(100));
        let turn = self.turn_due.get().then_some(now);
        let wake = wake_deadline(wake, self.redraw_asked.get());
        [wake, files, rest, retry, self.frame_due, turn]
            .into_iter()
            .flatten()
            .min()
    }

    /// What this window has to look at: the stylesheet and watched files, and
    /// image files and the runner's stop request.
    fn follows(&self) -> (bool, bool) {
        hot::tiers(
            self.options.stylesheet.is_some(),
            self.context.watched_paths().len(),
            self.context.image_paths().len(),
            self.runner,
        )
    }

    /// The stylesheet and the files the view asked to watch.
    fn followed_paths(&self) -> impl Iterator<Item = &Path> {
        self.options
            .stylesheet
            .as_deref()
            .into_iter()
            .chain(self.context.watched_paths().iter().map(PathBuf::as_path))
    }

    /// Applies the OS preference when the window follows the system theme.
    /// While the high-contrast theme is shown it is kept for later.
    pub(crate) fn system_theme(&mut self, theme: Option<winit::window::Theme>) {
        if self.options.theme == ThemeChoice::System {
            let theme = match theme {
                Some(winit::window::Theme::Light) => Theme::light(),
                _ => Theme::dark(),
            };
            if let Some(theme) = self.contrast.keep(theme) {
                self.context.set_theme(theme);
            }
        }
    }

    /// Installs the configured stylesheet when it is new or changed on disk,
    /// or the one built into the program when there is no file.
    /// Returns whether a sheet was installed; parse errors keep the previous sheet.
    pub(crate) fn load_stylesheet(&mut self) -> std::result::Result<bool, String> {
        hot::start_stylesheet(
            &mut self.options.stylesheet,
            self.options.stylesheet_text,
            &mut self.poller,
            &mut self.context,
            Instant::now(),
        )
    }

    /// The window is to close, or the application is yet to say whether it may.
    pub(crate) fn closing(&self) -> bool {
        self.close_requested || self.close_asked
    }

    /// The tick for the stylesheet and watched files.
    fn poll_followed(&mut self, now: Instant) {
        let redraw = hot::follow(
            self.options.stylesheet.as_deref(),
            &mut self.poller,
            &mut self.schedule,
            &mut self.context,
            now,
        );
        if redraw {
            self.request_redraw();
        }
    }

    /// The slow tick: image files and the development runner's stop request.
    fn poll_rest(&mut self) {
        self.images.request(&mut self.context, true);
        if !self.hot_stopping && hot::stop_requested() {
            self.hot_stopping = true;
            self.hot_save();
            self.close_requested = true;
        }
    }

    /// Notes where the window is while it is neither maximized nor
    /// minimized, between events, so that a window closed while
    /// maximized or minimized saves the size and place it returns to.
    pub(crate) fn track_window(&mut self) {
        if self.options.window_state.is_none() {
            return;
        }
        let Some(state) = &self.state else {
            return;
        };
        let window = &state.window;
        if window.is_maximized() || window.is_minimized() == Some(true) {
            return;
        }
        if let Some(normal) = Self::geometry(window) {
            self.normal_window = Some(normal);
        }
    }

    /// The window's place and size as they are now, or `None` while it has
    /// no size, as a minimized window on Windows has none.
    fn geometry(window: &winit::window::Window) -> Option<crate::window_memory::Remembered> {
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return None;
        }
        let scale = window.scale_factor() as f32;
        Some(crate::window_memory::Remembered {
            position: window
                .outer_position()
                .ok()
                .map(|corner| (corner.x, corner.y)),
            width: size.width as f32 / scale,
            height: size.height as f32 / scale,
            maximized: false,
        })
    }

    /// Saves where the window is to `AppOptions::window_state`, if it names a
    /// file, as the window closes or the application ends. A window that is
    /// maximized or minimized saves the size and place it returns to: the
    /// last ones it had in this run, else the ones it opened with from the
    /// file, else `AppOptions::size` with no position.
    pub(crate) fn remember_window(&self) {
        let (Some(path), Some(state)) = (&self.options.window_state, &self.state) else {
            return;
        };
        let window = &state.window;
        let maximized = window.is_maximized();
        let minimized = window.is_minimized() == Some(true);
        let now = Self::geometry(window).filter(|_| !maximized && !minimized);
        let normal = now
            .or(self.normal_window)
            .or_else(|| crate::window_memory::load(path))
            .unwrap_or(crate::window_memory::Remembered {
                position: None,
                width: self.options.size.width,
                height: self.options.size.height,
                maximized: false,
            });
        let remembered = crate::window_memory::Remembered {
            maximized,
            ..normal
        };
        if let Err(error) = crate::window_memory::save(path, &remembered) {
            crate::report(format_args!(
                "glassmere: window state not saved to {}: {error}",
                path.display()
            ));
        }
    }

    /// Declares once more so the view can hand over its state, then writes it
    /// with the window's geometry for the next start.
    fn hot_save(&mut self) {
        let Some(state) = &self.state else {
            return;
        };
        if !self.view.saves_state() {
            return;
        }
        self.context.set_now(self.started.elapsed());
        let text = {
            let shared = state.renderer.clone();
            let mut shared = shared.borrow_mut();
            self.view.hot_state(
                &mut self.context,
                self.logical_size,
                shared.renderer.text_system(),
            )
        };
        let scale = state.window.scale_factor() as f32;
        let size = state.window.inner_size();
        let window = state
            .window
            .outer_position()
            .ok()
            .filter(|_| size.width > 0 && size.height > 0)
            .map(|position| hot::SavedWindow {
                x: position.x,
                y: position.y,
                width: size.width as f32 / scale,
                height: size.height as f32 / scale,
            });
        if let Err(error) = hot::save(window, &text) {
            crate::report(format_args!("hot state not saved: {error}"));
        }
    }
}

/// The generation of the system's text size and the factor a window that
/// `follows` it draws at: 1.0 when it does not, or the system has none.
pub(crate) fn system_text(follows: bool) -> (usize, f64) {
    if !follows {
        return (0, 1.0);
    }
    let (generation, answer) = crate::system_motion::text_snapshot();
    (generation, f64::from(answer.unwrap_or(1.0)))
}

/// Whether `window` is an X11 window. GNOME's settings daemon counts the text
/// scaling factor into `Xft.dpi`, which winit reads as the scale factor, so
/// there it is applied already.
fn on_x11(window: &winit::window::Window) -> bool {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    matches!(
        window.window_handle().map(|handle| handle.as_raw()),
        Ok(RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_))
    )
}

/// The moment `at` on the window's clock is, or none when it is too far off
/// for an `Instant`: nothing is waited for then.
fn clock_instant(started: Instant, at: Duration) -> Option<Instant> {
    started.checked_add(at)
}

/// Files the operating system started the application with: the arguments
/// that name something on disk. An association opens a file this way, and so
/// does dragging one onto the executable.
fn opened_files() -> Vec<PathBuf> {
    std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter(|path| path.exists())
        .collect()
}

#[cfg(test)]
mod clock_tests {
    use super::clock_instant;
    use std::time::{Duration, Instant};

    #[test]
    fn a_wake_too_far_off_for_an_instant_is_not_waited_for() {
        let started = Instant::now();
        assert_eq!(
            clock_instant(started, Duration::from_secs(2)),
            Some(started + Duration::from_secs(2))
        );
        assert_eq!(clock_instant(started, Duration::from_secs(u64::MAX)), None);
    }
}

#[cfg(test)]
mod system_text_tests {
    use super::system_text;

    #[test]
    fn a_window_that_does_not_follow_the_system_text_size_draws_at_one() {
        assert_eq!(system_text(false).1, 1.0);
        assert_eq!(system_text(false).0, 0, "the system is not asked");
        let (_, followed) = system_text(true);
        assert!((0.5..=3.0).contains(&followed));
    }
}
