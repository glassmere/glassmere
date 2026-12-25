//! Event-driven desktop host with logical coordinates and a wgpu surface.
#![warn(missing_docs)]
mod accessibility;
mod application;
mod conversions;
mod desktop;
mod diagnostics;
mod error;
mod graphics;
mod high_contrast;
pub mod hot;
mod images;
mod input;
mod instance;
mod os_drag;
mod placement;
mod platform;
mod reduced_motion;
#[cfg(unix)]
mod shutdown;
mod startup;
mod system_motion;
mod wakeup;
mod window;
mod window_memory;
pub use error::RunError;
use glassmere_core::{App, Context, Effects, FrameStats, Theme, Ui, app::Action};
pub use glassmere_core::{Mailbox, MessageSender};
pub use glassmere_render_wgpu::Font;
use glassmere_render_wgpu::{Renderer, TextSystem};
use glassmere_scene::{Color, Size};
pub use graphics::{
    GpuMemoryPolicy, GpuPowerPreference, GpuPresentMode, GraphicsBackend, GraphicsOptions,
};
use high_contrast::FOLLOW_SYSTEM_CONTRAST;
use reduced_motion::FOLLOW_SYSTEM_MOTION;
use startup::STARTED;
use std::{path::PathBuf, sync::atomic::Ordering, time::Instant};

/// Whether an application collects the host's warnings as `tracing` events.
fn traced() -> bool {
    tracing::enabled!(target: "glassmere", tracing::Level::WARN)
}

/// Reports a problem as a `tracing` warning on the `glassmere` target when
/// the application collects such events, and on standard error otherwise,
/// where a developer sees it in an application that collects none.
#[expect(
    clippy::print_stderr,
    reason = "a failed reload or a fall back has to show without a subscriber"
)]
pub(crate) fn report(message: std::fmt::Arguments<'_>) {
    if traced() {
        tracing::warn!(target: "glassmere", "{message}");
    } else {
        eprintln!("{message}");
    }
}

/// What an application draws itself, registered once the window has a GPU
/// renderer. Inside it, `Renderer::set_custom_draw` takes a callback for an id,
/// and a `Primitive::Custom` with that id in a `CustomWidget` is where it
/// draws. Nothing runs on a window painted without a graphics adapter.
///
/// The closure has to be `Send`. It is called on the event loop's thread,
/// when a window opens. Under `GraphicsBackend::Adaptive` the window has no
/// GPU renderer then: one is asked for at its first frame, and the closure is
/// called when it is made.
///
/// ```
/// use glassmere_winit::{AppOptions, GpuSetup};
///
/// let options = AppOptions {
///     gpu: Some(GpuSetup::new(|renderer| {
///         renderer.set_custom_draw(7, Some(Box::new(|draw| { /* wgpu here */ })));
///     })),
///     ..AppOptions::default()
/// };
/// ```
#[derive(Clone)]
pub struct GpuSetup(SharedSetup);

type SharedSetup = std::sync::Arc<std::sync::Mutex<dyn FnMut(&mut Renderer) + Send>>;

impl GpuSetup {
    /// Wraps `setup`, which is called with the GPU renderer each time a window
    /// gets one with these options, to register custom draw callbacks on it.
    /// Windows share one renderer, so a later window calls it again on the
    /// renderer the first one made. A window whose graphics were lost calls
    /// it once more on the new renderer it gets, which has none of the old
    /// one's callbacks or GPU resources.
    pub fn new(setup: impl FnMut(&mut Renderer) + Send + 'static) -> Self {
        Self(std::sync::Arc::new(std::sync::Mutex::new(setup)))
    }
}

impl std::fmt::Debug for GpuSetup {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("GpuSetup")
    }
}

/// Which screen a window opens on, and where.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Placement {
    /// Wherever the system puts it, which is usually sensible.
    #[default]
    System,
    /// In the middle of the screen the pointer is on, or of the primary one
    /// when the host cannot tell where the pointer is. winit 0.30 has no
    /// query for the pointer, so the host knows it only as the last position
    /// winit reported inside one of the application's windows, and only while
    /// that window has not reported the pointer leaving; it is placed on the
    /// screen that holds that point, or, where the window cannot report its
    /// own position, on the screen the window is on. With no window under the
    /// pointer, which is always so for the first window, it is the primary
    /// screen, or the first one when the system names no primary. The window
    /// is then moved with `Window::set_outer_position`, which winit's
    /// documentation lists as unsupported on Wayland.
    Centered,
    /// In the middle of the screen its owner is on. A window the application
    /// opens with a `modal_owner` has this placement, whatever the main
    /// window's. The owner's screen is the one winit's `Window::current_monitor`
    /// names for it; a window without an owner, such as the first one, or
    /// whose owner's screen it cannot name, is placed as `Centered` is.
    WithOwner,
    /// In the middle of the screen whose name contains this text, ignoring
    /// case, or of the primary one when nothing matches. The names are the
    /// platform's own, as the display settings show them.
    Named(String),
}
type Result<T> = std::result::Result<T, RunError>;

/// Which theme a window starts with and follows. While the system asks for
/// high contrast, either is replaced by `Theme::high_contrast` or, for a light
/// contrast theme, `Theme::high_contrast_light`, see
/// [`follow_system_high_contrast`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum ThemeChoice {
    /// The OS light/dark preference, re-applied when the OS switches; the dark
    /// theme when the OS reports none.
    System,
    /// This theme, set when the window opens; the OS preference is not
    /// followed.
    Fixed(Theme),
}

/// Where the window's reading and layout direction comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum DirectionChoice {
    /// Right-to-left when the OS locale's language is one that
    /// `locale_direction` lists as right-to-left, left-to-right otherwise.
    #[default]
    Auto,
    /// Always left-to-right.
    Ltr,
    /// Always right-to-left.
    Rtl,
}

impl DirectionChoice {
    /// The direction to lay out with: the one chosen, or for `Auto` the one
    /// `locale_direction` gives for the OS locale, left-to-right when the
    /// locale cannot be read.
    #[must_use]
    pub fn resolve(self) -> glassmere_core::Direction {
        match self {
            Self::Ltr => glassmere_core::Direction::Ltr,
            Self::Rtl => glassmere_core::Direction::Rtl,
            Self::Auto => sys_locale::get_locale()
                .map_or(glassmere_core::Direction::Ltr, |locale| {
                    locale_direction(&locale)
                }),
        }
    }
}

/// Direction of a BCP 47 locale such as `he-IL` or `ar`, by its language.
#[must_use]
pub fn locale_direction(locale: &str) -> glassmere_core::Direction {
    // Languages whose usual script is Arabic, Hebrew, Thaana or Syriac.
    const RTL: [&str; 12] = [
        "ar", "he", "iw", "fa", "ur", "yi", "ps", "sd", "ug", "dv", "ckb", "syr",
    ];
    let language = locale
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if RTL.contains(&language.as_str()) {
        glassmere_core::Direction::Rtl
    } else {
        glassmere_core::Direction::Ltr
    }
}

#[cfg(test)]
mod direction_tests {
    use super::{DirectionChoice, locale_direction};
    use glassmere_core::Direction;

    #[test]
    fn locales_map_to_directions_by_language() {
        for locale in [
            "ar", "ar-EG", "he-IL", "iw_IL", "fa-IR", "ur-PK", "ckb-IQ", "AR-sa",
        ] {
            assert_eq!(locale_direction(locale), Direction::Rtl, "{locale}");
        }
        for locale in ["en-US", "sk-SK", "ja", "", "arn-CL", "hello"] {
            assert_eq!(locale_direction(locale), Direction::Ltr, "{locale}");
        }
        assert_eq!(DirectionChoice::Rtl.resolve(), Direction::Rtl);
        assert_eq!(DirectionChoice::Ltr.resolve(), Direction::Ltr);
    }
}

/// Sets whether a window follows the system's reduced-motion preference.
///
/// By default it does, where the framework can read it: on Windows, and on
/// Linux and the BSDs where `gsettings` reports it. On Linux and the BSDs
/// reading it starts the `gsettings` tool, on a background thread. An
/// application that must not start processes calls this with `false` before
/// [`run`], and then `AppOptions::reduced_motion` alone decides. Setting
/// `GLASSMERE_SYSTEM_MOTION=off` in the environment has the same effect.
pub fn follow_system_reduced_motion(follow: bool) {
    FOLLOW_SYSTEM_MOTION.store(follow, Ordering::Relaxed);
}

/// Sets whether windows follow the system's high-contrast setting.
///
/// By default they do, where the framework can read it: on Windows, when a
/// contrast theme is on, and on Linux and the BSDs where `gsettings` reports
/// `org.gnome.desktop.a11y.interface high-contrast`. macOS is not read. While
/// the system asks for it, a window shows [`Theme::high_contrast`], or
/// [`Theme::high_contrast_light`] when the system's contrast theme is a light
/// one (on Windows, the window colour of the system's colours; elsewhere
/// `org.gnome.desktop.interface color-scheme`, light unless it is
/// `prefer-dark`), in place of its own theme, with the tokens of an installed
/// stylesheet on top, and
/// `Context::high_contrast` is true, which gives controls a border;
/// `Effects::set_theme` does not change the theme until the setting ends. On
/// Linux and the BSDs reading it starts the `gsettings` tool, on a background
/// thread. An application that has its own high-contrast look, or must not
/// start processes, calls this with `false` before [`run`]. Setting
/// `GLASSMERE_SYSTEM_CONTRAST=off` in the environment has the same effect.
pub fn follow_system_high_contrast(follow: bool) {
    FOLLOW_SYSTEM_CONTRAST.store(follow, Ordering::Relaxed);
}

/// How an application's windows are created and what they follow. Every field
/// has a default (see `Default`), so an application names only the ones it
/// changes. A window the application opens later takes the main window's
/// options, except that it has its own `title` and `size` and its `placement`:
/// `Placement::WithOwner` when its `WindowRequest` has a `modal_owner`, and
/// `Placement::System` otherwise.
#[derive(Clone, Debug)]
pub struct AppOptions {
    /// The window's title: given to the system when the window opens, the
    /// label of the window's root node in the accessibility tree, and the text
    /// `Ui::app_bar` shows when its `AppBar` has no title of its own.
    pub title: String,
    /// The inner size the window opens at, in logical pixels. After a
    /// development restart the first window opens at the size the previous run
    /// saved, when it saved one.
    pub size: Size,
    /// Clear color; `None` uses the active theme's window token, and so does
    /// a window that shows the high-contrast theme.
    pub background: Option<Color>,
    /// Useful for unattended native-window smoke checks; None runs until closed.
    pub frame_limit: Option<u64>,
    /// Which graphics backend renders the windows and how the device is set
    /// up. Taken from the options given to `run`: every window shares that
    /// device and renderer, and a window opened later has its own `graphics`
    /// replaced by them.
    pub graphics: GraphicsOptions,
    /// Registers the application's own GPU drawing when the window gets a GPU
    /// renderer.
    pub gpu: Option<GpuSetup>,
    /// Which screen the window opens on. Multiple monitors otherwise need no
    /// care: each window follows the scale factor of the screen it is on.
    pub placement: Placement,
    /// The inspector: F12 opens an inspector window for this window, and
    /// `GLASSMERE_INSPECT` in the environment opens it at start. While this
    /// is off neither does, and the window keeps no record of its input
    /// events for the inspector's Events tab.
    ///
    /// On by default in a debug build and off in a release build, so that an
    /// application does not ship the inspector unasked: `true` keeps it in a
    /// release build, to read the frame times of one, and `false` leaves it
    /// out of a debug build. A debug build is one with debug assertions,
    /// which Cargo's `dev` profile has and its `release` profile does not.
    pub devtools: bool,
    /// Whether the window follows the OS light or dark preference (dark when
    /// the OS reports none) or keeps a fixed theme.
    pub theme: ThemeChoice,
    /// A stylesheet file installed at start and reloaded when it changes on disk.
    pub stylesheet: Option<PathBuf>,
    /// A stylesheet built into the program, as `include_str!` gives it. It is
    /// installed at start when `stylesheet` is not set or its file is missing,
    /// so a release binary copied to another machine keeps its look, and
    /// `stylesheet` is left for development, where it reloads the file; a
    /// missing file is then not looked at again. A file that exists wins. A
    /// mistake in the text ends `run` with an error, as one in the file does.
    /// A relative `url(...)` in it stays as written, so it is read from the
    /// working directory: there is no sheet's folder to make it relative to.
    pub stylesheet_text: Option<&'static str>,
    /// Skips animations. Animations are also skipped while the OS asks for
    /// reduced motion (read on Windows and, where `gsettings` reports it, on
    /// Linux), so `false` means "follow the system", not "always animate";
    /// `true` forces them off, and then the system is not asked. The system
    /// is not asked either after `follow_system_reduced_motion(false)` or with
    /// `GLASSMERE_SYSTEM_MOTION=off` in the environment.
    pub reduced_motion: bool,
    /// Whether Left and Right move on screen or in reading order in
    /// bidirectional text.
    pub caret_movement: glassmere_core::CaretMovement,
    /// The pointer over a button, a check box, a tab or a link: a hand
    /// (`Cursor::Pointer`) by default. `Cursor::Default` is the arrow a browser
    /// shows there. A node's own `Style::cursor` still wins.
    pub pressable_cursor: glassmere_core::Cursor,
    /// Layout and text direction of the window.
    pub direction: DirectionChoice,
    /// The system's title bar and border. Without them the window has no way
    /// to be moved or resized but the one the application draws.
    pub decorations: bool,
    /// Whether the window is created resizable, as winit's `with_resizable`.
    /// `size` is what it opens at either way.
    pub resizable: bool,
    /// The smallest the window can be dragged to, in logical pixels, for a
    /// layout that does not fit in less. `None` leaves it to the system. Windows
    /// the application opens inherit it, as they do the rest of these options.
    pub min_size: Option<Size>,
    /// The largest the window can be dragged to, in logical pixels.
    pub max_size: Option<Size>,
    /// The name the desktop knows the application by: the Wayland `app_id`
    /// and the X11 `WM_CLASS` on Linux, which a `<app_id>.desktop` file is
    /// matched against for the taskbar icon and grouping, and the
    /// application name notifications are posted under. `None` uses the
    /// executable's file name. On Windows, posting a notification registers
    /// the id for the user, with the window's title as the name shown, unless
    /// a name is registered for it already. Read when a window opens.
    pub app_id: Option<String>,
    /// The window's icon, on Windows and X11. A Wayland compositor takes the
    /// icon from the `.desktop` file that `app_id` names instead, and macOS
    /// from the application bundle. A vector image is not used. Read when a
    /// window opens.
    pub icon: Option<glassmere_scene::Image>,
    /// Fonts the application ships with itself, such as its brand typeface or
    /// an icon font, so that text looks the same on every system whatever is
    /// installed there. A style uses one by its family name with
    /// `Style::font_family` (stylesheet `font-family: "Inter"`), as it would
    /// an installed font, and setting it on the root sets it for the whole
    /// window. Loaded once, when the first window opens, and shared by every
    /// window after it.
    ///
    /// ```no_run
    /// # use glassmere_winit::{AppOptions, Font};
    /// # static INTER: &[u8] = &[];
    /// let options = AppOptions {
    ///     // fonts: vec![Font::from_static(include_bytes!("../assets/Inter.ttf"))],
    ///     fonts: vec![Font::from_static(INTER)],
    ///     ..AppOptions::default()
    /// };
    /// ```
    pub fonts: Vec<Font>,
    /// A file where the main window's size, position and maximized state are
    /// kept between runs, so that it opens where the user left it. The
    /// window saves to it when it closes and opens from it the next time; a
    /// missing or damaged file opens the window from `size` and `placement`,
    /// as does a position that is no longer on any screen, such as one on a
    /// monitor that was unplugged. `None`, the default, keeps nothing.
    ///
    /// The application picks the place, usually its configuration directory.
    /// Only the main window uses it: windows the application opens later do
    /// not inherit it. After a development restart the window opens where the
    /// previous run left it instead. Wayland does not tell an application
    /// where its window is, so there only the size and the maximized state
    /// are kept.
    pub window_state: Option<PathBuf>,
    /// Lets Ctrl (Command on macOS) with `=` or `+`, `-` and `0` zoom the
    /// window's view in, out and back to 100%, through the steps of
    /// `ZOOM_STEPS`, as a browser does. The application's own shortcuts on
    /// those keys come first. `false`, the default, leaves the keys to the
    /// application; `Effects::set_zoom` works either way.
    pub zoom_keys: bool,
    /// Follows the size of text the user chose for the whole system: Text
    /// size in Windows' accessibility settings, or GNOME's text scaling
    /// factor. As in Chromium and Electron, the whole view grows with it,
    /// text and the boxes around it alike, so a layout made for 100% still
    /// fits. On by default; `false` draws at the screen's scale and the
    /// application's zoom alone. On X11 GNOME already counts the setting
    /// into the screen's scale, so it is not applied again, and macOS has no
    /// such setting. A change is taken when a window gains focus.
    pub follow_system_text_size: bool,
    /// Keeps one instance of the application running for the user, as
    /// Electron's `requestSingleInstanceLock` does: a later start hands its
    /// arguments to the running one and ends before it opens a window. The
    /// running one brings its main window to the front and is told with
    /// `App::launched_again`. Instances are told apart by
    /// [`resolved_app_id`](Self::resolved_app_id). If the running one cannot
    /// be reached within a few seconds, the later start runs on its own.
    /// Off by default.
    pub single_instance: bool,
}

impl AppOptions {
    /// `app_id`, or the executable's file name when it is not set.
    #[must_use]
    pub fn resolved_app_id(&self) -> String {
        self.app_id
            .clone()
            .filter(|id| !id.is_empty())
            .or_else(|| {
                std::env::current_exe()
                    .ok()?
                    .file_stem()?
                    .to_str()
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "glassmere".to_owned())
    }

    /// The name notifications are registered under, when the application
    /// chose its own `app_id`.
    fn notification_name(&self) -> Option<&str> {
        self.app_id
            .as_ref()
            .filter(|id| !id.is_empty())
            .map(|_| &*self.title)
    }
}

/// Whether the inspector is on in a build whose debug assertions are
/// `debug_assertions`: in a debug build, which is what `cargo run` makes, and
/// not in a release build.
const fn inspector_by_default(debug_assertions: bool) -> bool {
    debug_assertions
}

impl Default for AppOptions {
    fn default() -> Self {
        Self {
            title: "Glassmere".into(),
            size: Size::new(900.0, 650.0),
            background: None,
            frame_limit: None,
            graphics: GraphicsOptions::default(),
            gpu: None,
            placement: Placement::default(),
            devtools: inspector_by_default(cfg!(debug_assertions)),
            theme: ThemeChoice::System,
            stylesheet: None,
            stylesheet_text: None,
            reduced_motion: false,
            caret_movement: glassmere_core::CaretMovement::Visual,
            pressable_cursor: glassmere_core::Cursor::Pointer,
            direction: DirectionChoice::Auto,
            decorations: true,
            resizable: true,
            min_size: None,
            max_size: None,
            app_id: None,
            icon: None,
            fonts: Vec::new(),
            window_state: None,
            zoom_keys: false,
            follow_system_text_size: true,
            single_instance: false,
        }
    }
}

#[cfg(test)]
mod devtools_tests {
    use super::{AppOptions, inspector_by_default};

    /// The inspector is the developer's. A debug build, which is what
    /// `cargo run` makes, has it unless the application turns it off, and a
    /// release build has it only where the application turns it on.
    #[test]
    fn the_inspector_is_on_by_default_in_a_debug_build_and_off_in_a_release_build() {
        // Both builds, whichever this test is built as.
        assert!(
            inspector_by_default(true),
            "F12 opens the inspector in a debug build"
        );
        assert!(
            !inspector_by_default(false),
            "a release build has no inspector it was not asked for"
        );
        assert_eq!(
            AppOptions::default().devtools,
            inspector_by_default(cfg!(debug_assertions))
        );
    }
}

/// Collects the `tracing` events a closure logs, for tests.
#[cfg(test)]
mod collected {
    use std::sync::{Arc, Mutex};
    use tracing::field::{Field, Visit};
    use tracing::span::{Attributes, Id, Record};
    use tracing::{Event, Metadata, Subscriber};

    struct Collector(Arc<Mutex<Vec<(String, String)>>>);

    struct Message(String);

    impl Visit for Message {
        fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
            if field.name() == "message" {
                self.0 = format!("{value:?}");
            }
        }
    }

    impl Subscriber for Collector {
        fn enabled(&self, _: &Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, _: &Attributes<'_>) -> Id {
            Id::from_u64(1)
        }
        fn record(&self, _: &Id, _: &Record<'_>) {}
        fn record_follows_from(&self, _: &Id, _: &Id) {}
        fn event(&self, event: &Event<'_>) {
            let mut message = Message(String::new());
            event.record(&mut message);
            let level = event.metadata().level().to_string();
            self.0.lock().unwrap().push((level, message.0));
        }
        fn enter(&self, _: &Id) {}
        fn exit(&self, _: &Id) {}
    }

    /// The level and message of every event `run` logs on this thread.
    pub(crate) fn events(run: impl FnOnce()) -> Vec<(String, String)> {
        let events = Arc::new(Mutex::new(Vec::new()));
        tracing::subscriber::with_default(Collector(events.clone()), run);
        events.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod report_tests {
    use super::{collected, report, traced};

    /// Set in the child process of
    /// `a_report_without_a_collector_is_printed_on_standard_error`.
    const REPORTING: &str = "GLASSMERE_TEST_REPORT_TO_STDERR";

    #[test]
    fn a_report_is_a_tracing_warning_where_one_is_collected() {
        assert!(!traced(), "no subscriber: the report is not an event");
        let events = collected::events(|| {
            assert!(traced());
            report(format_args!("glassmere: {} not loaded", "a file"));
        });
        assert_eq!(
            events,
            [("WARN".to_owned(), "glassmere: a file not loaded".to_owned())]
        );
    }

    #[test]
    fn a_report_without_a_collector_is_printed_on_standard_error() {
        // The harness captures what a test prints, so what reaches standard
        // error shows only in a process of its own, run with `--nocapture`.
        if std::env::var_os(REPORTING).is_some() {
            report(format_args!("glassmere: no collector"));
            collected::events(|| report(format_args!("glassmere: a collector")));
            return;
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "a_report_without_a_collector",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(REPORTING, "1")
            .output()
            .unwrap();
        let printed = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{printed}");
        assert!(
            printed
                .lines()
                .any(|line| line == "glassmere: no collector"),
            "{printed}"
        );
        assert!(!printed.contains("a collector"), "{printed}");
    }
}

/// Runs an [`App`]: each batch of input becomes messages, `update` runs on
/// them, and a window's view declares at most once, only when something it
/// reads may have changed. The first window declares with `App::view`; the
/// windows `Effects::open_window` opens declare with `App::view_window`. The
/// app stops when its first window closes.
///
/// # Errors
///
/// Returns a [`RunError`] when the event loop cannot be created or ends with an
/// error, when a window or its graphics cannot be set up, or when the
/// stylesheet cannot be loaded.
pub fn run<A: App>(options: AppOptions, app: A) -> std::result::Result<(), RunError> {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a second run keeps the first start time"
    )]
    let _ = STARTED.set(Instant::now());
    desktop::run_app(options, app)
}

/// Runs a state and a view whose widgets send [`Action`]s, changes to apply
/// to the state: the closure form of [`run`], for small programs. Each
/// handler costs one `Rc` per declaration, so applications of any size use an
/// enum message with `run`.
///
/// # Errors
///
/// Returns what [`run`] returns.
pub fn run_with<S: 'static>(
    options: AppOptions,
    state: S,
    view: impl Fn(&S, &mut Ui<'_, Action<S>>) + 'static,
) -> std::result::Result<(), RunError> {
    run(options, Closures { state, view })
}

/// A state and a view, as an [`App`] whose messages are actions on it.
struct Closures<S, V> {
    state: S,
    view: V,
}

impl<S: 'static, V: Fn(&S, &mut Ui<'_, Action<S>>) + 'static> App for Closures<S, V> {
    type Message = Action<S>;

    fn update(&mut self, action: Action<S>, _effects: &mut Effects<'_, Action<S>>) {
        action(&mut self.state);
    }

    fn view(&self, ui: &mut Ui<'_, Action<S>>) {
        (self.view)(&self.state, ui);
    }
}

/// What a window declares: once per frame, as its view decides.
pub(crate) trait Declare {
    /// Declares if the view needs to, then lays out and paints.
    fn frame(&mut self, context: &mut Context, size: Size, text: &mut TextSystem) -> FrameStats;
    /// What the view keeps across a development restart.
    fn hot_state(&mut self, context: &mut Context, size: Size, text: &mut TextSystem) -> String;
    /// The next frame declares: the scale factor changed.
    fn invalidate(&mut self) {}
    /// Whether this window's state is saved for a development restart.
    fn saves_state(&self) -> bool {
        true
    }
}
