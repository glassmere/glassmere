//! Moving, sizing and closing the window from inside it.
//!
//! A window without the system's title bar has no way to be moved or resized
//! but the one the application draws, so these are what a title bar of your
//! own is made of. They are requests: the view asks, the host does it, and
//! on a press the platform takes the pointer over for as long as the drag
//! lasts.

use alloc::string::String;

/// Which edge or corner of the window a resize pulls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResizeEdge {
    /// The top edge.
    North,
    /// The bottom edge.
    South,
    /// The right edge.
    East,
    /// The left edge.
    West,
    /// The top right corner.
    NorthEast,
    /// The top left corner.
    NorthWest,
    /// The bottom right corner.
    SouthEast,
    /// The bottom left corner.
    SouthWest,
}

impl ResizeEdge {
    /// Every edge and corner, in the order `Ui::resize_frame` declares them.
    pub const ALL: [Self; 8] = [
        Self::North,
        Self::South,
        Self::West,
        Self::East,
        Self::NorthWest,
        Self::NorthEast,
        Self::SouthWest,
        Self::SouthEast,
    ];

    /// A short name, which is also the key each grip is declared under.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::South => "south",
            Self::East => "east",
            Self::West => "west",
            Self::NorthEast => "north-east",
            Self::NorthWest => "north-west",
            Self::SouthEast => "south-east",
            Self::SouthWest => "south-west",
        }
    }
}

/// What a view asks its window to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WindowCommand {
    /// Moves the window with the pointer until it is released. Ask on a
    /// press; the platform runs the drag itself, so no move or release
    /// arrives while it lasts.
    Drag,
    /// The same, pulling an edge or a corner.
    Resize(ResizeEdge),
    /// Minimizes the window.
    Minimize,
    /// Maximizes it, or restores it when it already is.
    ToggleMaximize,
    /// Closes the window.
    Close,
}

/// The smallest zoom a window takes: half the system's scale.
pub const MIN_ZOOM: f32 = 0.5;
/// The largest zoom a window takes: three times the system's scale.
pub const MAX_ZOOM: f32 = 3.0;
/// The steps the zoom keys go through, as a browser's do.
pub const ZOOM_STEPS: [f32; 13] = [
    0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0,
];

/// The zoom one step in from `zoom`, bigger when `bigger`: the next of
/// [`ZOOM_STEPS`], or the last one at either end. A zoom that is not a
/// finite number steps from 1.0, as `Context::set_zoom` takes it to be.
#[must_use]
pub fn zoom_step(zoom: f32, bigger: bool) -> f32 {
    let zoom = if zoom.is_finite() { zoom } else { 1.0 };
    if bigger {
        ZOOM_STEPS
            .into_iter()
            .find(|step| *step > zoom + 0.001)
            .unwrap_or(MAX_ZOOM)
    } else {
        ZOOM_STEPS
            .into_iter()
            .rev()
            .find(|step| *step < zoom - 0.001)
            .unwrap_or(MIN_ZOOM)
    }
}

/// A window `Effects::open_window` opened, for `App::view_window`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WindowId(pub u64);

impl WindowId {
    /// The window the app opens first, which declares with `App::view`.
    pub const MAIN: WindowId = WindowId(0);
}

/// A window to open: its title, its logical size, and the window it is modal
/// over, if it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowRequest {
    /// The title the window opens with.
    pub title: String,
    /// The size of the window, in logical pixels. With `None` the winit host
    /// opens it at 900 by 650, the size `AppOptions::default()` has.
    pub size: Option<glassmere_scene::Size>,
    /// The window this one is modal over: while it is open, the winit host
    /// keeps input from the owner. Only on Windows is the new window also an
    /// owned window of it.
    pub modal_owner: Option<WindowId>,
}

/// What the host says about the window, for a view that draws its own frame.
/// The winit host sets it before each declaration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowInfo {
    /// Whether the window is maximized.
    pub maximized: bool,
    /// Whether the window has the keyboard focus.
    pub focused: bool,
}

/// What the three caption buttons look like. On Windows they are the
/// system's own: the same glyphs from the same font, at the size and in the
/// boxes the shell uses, so a title bar an application draws is not a
/// near-miss of the one beside it. Everywhere else they are drawn from
/// characters every font has.
pub(crate) mod caption {
    use glassmere_scene::Color;

    /// The font the glyphs come from, when the platform has one of its own.
    /// Windows 10 has the same code points in Segoe MDL2 Assets, which the
    /// text system falls back to, and says so as a font diagnostic.
    #[cfg(windows)]
    pub(crate) const FONT: Option<&&str> = Some(&"Segoe Fluent Icons");
    #[cfg(not(windows))]
    pub(crate) const FONT: Option<&&str> = None;

    /// Segoe's caption glyphs, and plain characters where there is no Segoe.
    #[cfg(windows)]
    pub(crate) const MINIMIZE: &str = "\u{e921}";
    #[cfg(windows)]
    pub(crate) const MAXIMIZE: &str = "\u{e922}";
    #[cfg(windows)]
    pub(crate) const RESTORE: &str = "\u{e923}";
    #[cfg(windows)]
    pub(crate) const CLOSE: &str = "\u{e8bb}";
    #[cfg(not(windows))]
    pub(crate) const MINIMIZE: &str = "\u{2013}";
    #[cfg(not(windows))]
    pub(crate) const MAXIMIZE: &str = "\u{25a1}";
    #[cfg(not(windows))]
    pub(crate) const RESTORE: &str = "\u{2750}";
    #[cfg(not(windows))]
    pub(crate) const CLOSE: &str = "\u{2715}";

    /// The box each one sits in and the glyph's size in it, which are the
    /// shell's own measurements at a scale factor of one: the system's
    /// caption is 30 pixels tall, its buttons as tall as it.
    pub(crate) const WIDTH: f32 = 46.0;
    pub(crate) const HEIGHT: f32 = 30.0;
    pub(crate) const SIZE: f32 = 10.0;

    /// How much of the text colour a hovered or pressed button is washed
    /// with, out of 255.
    pub(crate) const WASH_HOVER: u8 = 26;
    pub(crate) const WASH_PRESSED: u8 = 46;

    /// What closing looks like under the pointer, which is the one colour
    /// every desktop agrees on.
    pub(crate) const CLOSE_HOVER: Color = Color::rgb(196, 43, 28);
    pub(crate) const CLOSE_PRESSED: Color = Color::rgb(155, 35, 23);
}

/// The application was started again while it was running, with
/// `AppOptions::single_instance`: the second start ended at once and handed
/// what it was started with to this one, as `App::launched_again`.
#[cfg(feature = "std")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Launch {
    /// The command line arguments of the second start, without the program.
    pub args: alloc::vec::Vec<std::ffi::OsString>,
    /// The directory the second start ran in, which relative arguments are
    /// relative to.
    pub directory: std::path::PathBuf,
    /// The arguments that name something on disk, made absolute against
    /// `directory`: what an association or a drop on the executable opens,
    /// as `Ui::opened_files` is for the first start.
    pub files: alloc::vec::Vec<std::path::PathBuf>,
}

#[cfg(feature = "std")]
impl Launch {
    /// A launch with these arguments, run in `directory`. `files` are the
    /// arguments that, joined to `directory`, exist.
    #[must_use]
    pub fn new(args: alloc::vec::Vec<std::ffi::OsString>, directory: std::path::PathBuf) -> Self {
        let files = args
            .iter()
            // `directory.join("")` is the directory itself.
            .filter(|arg| !arg.is_empty())
            .map(|arg| directory.join(arg))
            .filter(|path| path.exists())
            .collect();
        Self {
            args,
            directory,
            files,
        }
    }
}
