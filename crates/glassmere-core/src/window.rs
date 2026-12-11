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

/// What the three caption buttons look like. They are the system's: the same
/// glyphs, at the size and in the boxes the Windows shell uses, so a title bar
/// an application draws is not a near-miss of the one beside it. They are
/// drawn as paths rather than typed from a font, so that they are the same on
/// every platform and renderer, and where the system's caption font is not.
pub(crate) mod caption {
    use alloc::vec;
    use glassmere_scene::{Color, Path, Point, Primitive, Rect, Scene, Stroke};

    /// What a button holds. The text says which glyph it is and is never drawn:
    /// a button is named by its tooltip, as an icon button is.
    pub(crate) const MINIMIZE: &str = "\u{2013}";
    pub(crate) const MAXIMIZE: &str = "\u{25a1}";
    pub(crate) const RESTORE: &str = "\u{2750}";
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

    /// How round the corners of the squares are, along the line the stroke is
    /// centred on.
    const ROUND: f32 = 1.5;

    /// How far in from its box the cross's lines start: half a line's width
    /// across the diagonal.
    const TIP: f32 = 0.35;

    /// Draws the glyph `glyph` is the text of, `SIZE` square in the middle of
    /// `bounds`, as lines one pixel thick in `color`.
    pub(crate) fn paint(glyph: &str, bounds: Rect, color: Color, scene: &mut Scene) {
        // On whole pixels, with every line centred half a pixel in, so that
        // each is one crisp row or column of them at a scale factor of one.
        let x = libm::roundf(bounds.x + (bounds.width - SIZE) / 2.0);
        let y = libm::roundf(bounds.y + (bounds.height - SIZE) / 2.0);
        let at = |dx: f32, dy: f32| Point {
            x: x + dx,
            y: y + dy,
        };
        let square = |left: f32, top: f32, side: f32| {
            Path::rounded_rect(
                Rect {
                    x: x + left + 0.5,
                    y: y + top + 0.5,
                    width: side - 1.0,
                    height: side - 1.0,
                },
                ROUND,
            )
        };
        let paths = match glyph {
            MINIMIZE => {
                let mut line = Path::new();
                line.move_to(at(0.0, 5.5)).line_to(at(SIZE, 5.5));
                vec![line]
            }
            MAXIMIZE => vec![square(0.0, 0.0, SIZE)],
            RESTORE => {
                // The square in front, and the corner of the one behind it
                // that shows above and to the right of it.
                let (near, far) = (0.5, SIZE - 0.5);
                let mut behind = Path::new();
                behind
                    .move_to(at(2.5, 2.5))
                    .line_to(at(2.5, near + ROUND))
                    .quad_to(at(2.5, near), at(2.5 + ROUND, near))
                    .line_to(at(far - ROUND, near))
                    .quad_to(at(far, near), at(far, near + ROUND))
                    .line_to(at(far, 7.5 - ROUND))
                    .quad_to(at(far, 7.5), at(far - ROUND, 7.5))
                    .line_to(at(7.5, 7.5));
                vec![square(0.0, 2.0, SIZE - 2.0), behind]
            }
            // Each line a path of its own, so that they are not stroked as one
            // shape where they cross. A square end sticks out half a line
            // width at the corner, so they stop short of the box's corners for
            // the cross to be as wide as the squares are.
            _ => [(TIP, SIZE - TIP), (SIZE - TIP, TIP)]
                .map(|(from, to)| {
                    let mut line = Path::new();
                    line.move_to(at(from, TIP)).line_to(at(to, SIZE - TIP));
                    line
                })
                .into(),
        };
        for path in paths {
            scene.primitives.push(Primitive::Path {
                path,
                fill: None,
                stroke: Some(Stroke {
                    width: 1.0,
                    color,
                    ..Stroke::default()
                }),
            });
        }
    }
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
