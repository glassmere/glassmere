//! A built-in set of icons, from [Lucide](https://lucide.dev) (ISC
//! licence; the licence is in the crate's `icons/LICENSE-Lucide.txt`). Each function
//! returns the same [`Icon`] every time it is called, decoded once, so the
//! menus, tabs and tool buttons that hold it are not redrawn on every frame.
//! The icons are single-colour line drawings on a 24 by 24 grid, drawn in the
//! text colour like any [`Icon::new`].
//!
//! ```no_run
//! # use glassmere::{Command, Shortcut, icons};
//! let save = Command::with_id("save", "Save", Some(Shortcut::primary('s'))).icon(icons::save());
//! ```
//!
//! [`ALL`] lists every icon by name, for a gallery or for an icon chosen at
//! run time.
//!
//! The icons are built into the application that uses them, and their
//! licences (Lucide's ISC licence, and the MIT licence of Feather, which some
//! of them come from) ask that their notice go with every copy. [`LICENSE`]
//! is that notice, to show beside the application's own, such as in an About
//! box or a file of notices that ships with it.

use crate::{Icon, Image};
use std::sync::OnceLock;

/// The licence notice of the icons, which an application that uses them
/// ships with it.
pub const LICENSE: &str = include_str!("../icons/LICENSE-Lucide.txt");

/// The icon of `svg`, decoded on the first call and kept in `image`. The
/// set is tested to decode, so a failure is a bug in the crate.
fn cached(image: &'static OnceLock<Image>, svg: &'static [u8]) -> Icon {
    Icon::new(
        image
            .get_or_init(|| glassmere_image::decode(svg).expect("the built-in icons are valid SVG"))
            .clone(),
    )
}

/// An icon file of the set, with the cell that keeps it decoded.
macro_rules! icon {
    ($file:literal) => {{
        static IMAGE: OnceLock<Image> = OnceLock::new();
        cached(&IMAGE, include_bytes!(concat!("../icons/", $file, ".svg")))
    }};
}

/// A page with a plus: a new document.
///
/// Lucide's `file-plus`.
pub fn new_file() -> Icon {
    icon!("file-plus")
}

/// A page: a document.
///
/// Lucide's `file`.
pub fn file() -> Icon {
    icon!("file")
}

/// A closed folder.
///
/// Lucide's `folder`.
pub fn folder() -> Icon {
    icon!("folder")
}

/// An open folder: open a file.
///
/// Lucide's `folder-open`.
pub fn open_folder() -> Icon {
    icon!("folder-open")
}

/// A floppy disk: save.
///
/// Lucide's `save`.
pub fn save() -> Icon {
    icon!("save")
}

/// Two pages: copy.
///
/// Lucide's `copy`.
pub fn copy() -> Icon {
    icon!("copy")
}

/// A clipboard: paste.
///
/// Lucide's `clipboard-paste`.
pub fn paste() -> Icon {
    icon!("clipboard-paste")
}

/// Scissors: cut.
///
/// Lucide's `scissors`.
pub fn cut() -> Icon {
    icon!("scissors")
}

/// An arrow bending back: undo.
///
/// Lucide's `undo-2`.
pub fn undo() -> Icon {
    icon!("undo-2")
}

/// An arrow bending forward: redo.
///
/// Lucide's `redo-2`.
pub fn redo() -> Icon {
    icon!("redo-2")
}

/// A magnifying glass: search or find.
///
/// Lucide's `search`.
pub fn search() -> Icon {
    icon!("search")
}

/// Find and replace.
///
/// Lucide's `replace`.
pub fn replace() -> Icon {
    icon!("replace")
}

/// A cog: settings or preferences.
///
/// Lucide's `settings`.
pub fn settings() -> Icon {
    icon!("settings")
}

/// A plus: add.
///
/// Lucide's `plus`.
pub fn add() -> Icon {
    icon!("plus")
}

/// A minus: remove.
///
/// Lucide's `minus`.
pub fn remove() -> Icon {
    icon!("minus")
}

/// A cross: close or dismiss.
///
/// Lucide's `x`.
pub fn close() -> Icon {
    icon!("x")
}

/// A tick: done, or a checked state.
///
/// Lucide's `check`.
pub fn check() -> Icon {
    icon!("check")
}

/// A chevron pointing up.
///
/// Lucide's `chevron-up`.
pub fn chevron_up() -> Icon {
    icon!("chevron-up")
}

/// A chevron pointing down: open a list.
///
/// Lucide's `chevron-down`.
pub fn chevron_down() -> Icon {
    icon!("chevron-down")
}

/// A chevron pointing left: back.
///
/// Lucide's `chevron-left`.
pub fn chevron_left() -> Icon {
    icon!("chevron-left")
}

/// A chevron pointing right: forward, or a submenu.
///
/// Lucide's `chevron-right`.
pub fn chevron_right() -> Icon {
    icon!("chevron-right")
}

/// An arrow pointing up.
///
/// Lucide's `arrow-up`.
pub fn arrow_up() -> Icon {
    icon!("arrow-up")
}

/// An arrow pointing down.
///
/// Lucide's `arrow-down`.
pub fn arrow_down() -> Icon {
    icon!("arrow-down")
}

/// An arrow pointing left.
///
/// Lucide's `arrow-left`.
pub fn arrow_left() -> Icon {
    icon!("arrow-left")
}

/// An arrow pointing right.
///
/// Lucide's `arrow-right`.
pub fn arrow_right() -> Icon {
    icon!("arrow-right")
}

/// A bin: delete.
///
/// Lucide's `trash-2`.
pub fn delete() -> Icon {
    icon!("trash-2")
}

/// A pencil: edit or rename.
///
/// Lucide's `pencil`.
pub fn edit() -> Icon {
    icon!("pencil")
}

/// An i in a circle: information.
///
/// Lucide's `info`.
pub fn info() -> Icon {
    icon!("info")
}

/// An exclamation mark in a triangle: a warning.
///
/// Lucide's `triangle-alert`.
pub fn warning() -> Icon {
    icon!("triangle-alert")
}

/// An exclamation mark in a circle: something needs attention.
///
/// Lucide's `circle-alert`.
pub fn alert() -> Icon {
    icon!("circle-alert")
}

/// A cross in a circle: an error.
///
/// Lucide's `circle-x`.
pub fn error() -> Icon {
    icon!("circle-x")
}

/// A tick in a circle: success.
///
/// Lucide's `circle-check`.
pub fn success() -> Icon {
    icon!("circle-check")
}

/// A question mark in a circle: help.
///
/// Lucide's `circle-help`.
pub fn help() -> Icon {
    icon!("circle-help")
}

/// Two arrows in a circle: refresh or reload.
///
/// Lucide's `refresh-cw`.
pub fn refresh() -> Icon {
    icon!("refresh-cw")
}

/// An arrow down onto a tray: download or export.
///
/// Lucide's `download`.
pub fn download() -> Icon {
    icon!("download")
}

/// An arrow up from a tray: upload or import.
///
/// Lucide's `upload`.
pub fn upload() -> Icon {
    icon!("upload")
}

/// An arrow leaving a box: open elsewhere.
///
/// Lucide's `external-link`.
pub fn external_link() -> Icon {
    icon!("external-link")
}

/// An eye: show, or visible.
///
/// Lucide's `eye`.
pub fn show() -> Icon {
    icon!("eye")
}

/// A struck-out eye: hide, or hidden.
///
/// Lucide's `eye-off`.
pub fn hide() -> Icon {
    icon!("eye-off")
}

/// A closed padlock: locked.
///
/// Lucide's `lock`.
pub fn lock() -> Icon {
    icon!("lock")
}

/// An open padlock: unlocked.
///
/// Lucide's `lock-open`.
pub fn unlock() -> Icon {
    icon!("lock-open")
}

/// A person: a user or an account.
///
/// Lucide's `user`.
pub fn user() -> Icon {
    icon!("user")
}

/// A house: home.
///
/// Lucide's `house`.
pub fn home() -> Icon {
    icon!("house")
}

/// Three lines: a menu.
///
/// Lucide's `menu`.
pub fn menu() -> Icon {
    icon!("menu")
}

/// Three dots in a row: more actions.
///
/// Lucide's `ellipsis`.
pub fn more() -> Icon {
    icon!("ellipsis")
}

/// Three dots in a column: more actions.
///
/// Lucide's `ellipsis-vertical`.
pub fn more_vertical() -> Icon {
    icon!("ellipsis-vertical")
}

/// A funnel: filter.
///
/// Lucide's `funnel`.
pub fn filter() -> Icon {
    icon!("funnel")
}

/// Arrows up and down: sort.
///
/// Lucide's `arrow-up-down`.
pub fn sort() -> Icon {
    icon!("arrow-up-down")
}

/// A star: a favourite.
///
/// Lucide's `star`.
pub fn star() -> Icon {
    icon!("star")
}

/// A heart: like.
///
/// Lucide's `heart`.
pub fn heart() -> Icon {
    icon!("heart")
}

/// A bell: notifications.
///
/// Lucide's `bell`.
pub fn bell() -> Icon {
    icon!("bell")
}

/// A calendar: a date.
///
/// Lucide's `calendar`.
pub fn calendar() -> Icon {
    icon!("calendar")
}

/// A clock: a time.
///
/// Lucide's `clock`.
pub fn clock() -> Icon {
    icon!("clock")
}

/// A picture: an image.
///
/// Lucide's `image`.
pub fn image() -> Icon {
    icon!("image")
}

/// A triangle: play.
///
/// Lucide's `play`.
pub fn play() -> Icon {
    icon!("play")
}

/// Two bars: pause.
///
/// Lucide's `pause`.
pub fn pause() -> Icon {
    icon!("pause")
}

/// A square: stop.
///
/// Lucide's `square`.
pub fn stop() -> Icon {
    icon!("square")
}

/// A magnifying glass with a plus: zoom in.
///
/// Lucide's `zoom-in`.
pub fn zoom_in() -> Icon {
    icon!("zoom-in")
}

/// A magnifying glass with a minus: zoom out.
///
/// Lucide's `zoom-out`.
pub fn zoom_out() -> Icon {
    icon!("zoom-out")
}

/// Arrows apart: maximize or full screen.
///
/// Lucide's `maximize-2`.
pub fn maximize() -> Icon {
    icon!("maximize-2")
}

/// Arrows together: minimize or leave full screen.
///
/// Lucide's `minimize-2`.
pub fn minimize() -> Icon {
    icon!("minimize-2")
}

/// A bold B.
///
/// Lucide's `bold`.
pub fn bold() -> Icon {
    icon!("bold")
}

/// An italic I.
///
/// Lucide's `italic`.
pub fn italic() -> Icon {
    icon!("italic")
}

/// An underlined U.
///
/// Lucide's `underline`.
pub fn underline() -> Icon {
    icon!("underline")
}

/// A struck-through S.
///
/// Lucide's `strikethrough`.
pub fn strikethrough() -> Icon {
    icon!("strikethrough")
}

/// A bulleted list.
///
/// Lucide's `list`.
pub fn bulleted_list() -> Icon {
    icon!("list")
}

/// A numbered list.
///
/// Lucide's `list-ordered`.
pub fn numbered_list() -> Icon {
    icon!("list-ordered")
}

/// Lines aligned to the left.
///
/// Lucide's `align-left`.
pub fn align_left() -> Icon {
    icon!("align-left")
}

/// Centred lines.
///
/// Lucide's `align-center`.
pub fn align_center() -> Icon {
    icon!("align-center")
}

/// Lines aligned to the right.
///
/// Lucide's `align-right`.
pub fn align_right() -> Icon {
    icon!("align-right")
}

/// Two chain links: a link.
///
/// Lucide's `link`.
pub fn link() -> Icon {
    icon!("link")
}

/// A printer: print.
///
/// Lucide's `printer`.
pub fn print() -> Icon {
    icon!("printer")
}

/// An arrow leaving a door: sign out.
///
/// Lucide's `log-out`.
pub fn log_out() -> Icon {
    icon!("log-out")
}

/// An envelope: mail.
///
/// Lucide's `mail`.
pub fn mail() -> Icon {
    icon!("mail")
}

/// A sun: the light theme.
///
/// Lucide's `sun`.
pub fn light() -> Icon {
    icon!("sun")
}

/// A moon: the dark theme.
///
/// Lucide's `moon`.
pub fn dark() -> Icon {
    icon!("moon")
}

/// Three joined dots: share.
///
/// Lucide's `share-2`.
pub fn share() -> Icon {
    icon!("share-2")
}

/// A bookmark.
///
/// Lucide's `bookmark`.
pub fn bookmark() -> Icon {
    icon!("bookmark")
}

/// A tag: a label or category.
///
/// Lucide's `tag`.
pub fn tag() -> Icon {
    icon!("tag")
}

/// Two columns of dots: a handle to drag.
///
/// Lucide's `grip-vertical`.
pub fn grip() -> Icon {
    icon!("grip-vertical")
}

/// A window with a side panel: show or hide the sidebar.
///
/// Lucide's `panel-left`.
pub fn sidebar() -> Icon {
    icon!("panel-left")
}

/// A prompt: a terminal.
///
/// Lucide's `terminal`.
pub fn terminal() -> Icon {
    icon!("terminal")
}

/// Angle brackets: code.
///
/// Lucide's `code`.
pub fn code() -> Icon {
    icon!("code")
}

/// Every icon by the name of its function, in the order of this module.
#[expect(
    clippy::type_complexity,
    reason = "a name and a constructor, which a type alias would only hide"
)]
pub const ALL: &[(&str, fn() -> Icon)] = &[
    ("new_file", new_file),
    ("file", file),
    ("folder", folder),
    ("open_folder", open_folder),
    ("save", save),
    ("copy", copy),
    ("paste", paste),
    ("cut", cut),
    ("undo", undo),
    ("redo", redo),
    ("search", search),
    ("replace", replace),
    ("settings", settings),
    ("add", add),
    ("remove", remove),
    ("close", close),
    ("check", check),
    ("chevron_up", chevron_up),
    ("chevron_down", chevron_down),
    ("chevron_left", chevron_left),
    ("chevron_right", chevron_right),
    ("arrow_up", arrow_up),
    ("arrow_down", arrow_down),
    ("arrow_left", arrow_left),
    ("arrow_right", arrow_right),
    ("delete", delete),
    ("edit", edit),
    ("info", info),
    ("warning", warning),
    ("alert", alert),
    ("error", error),
    ("success", success),
    ("help", help),
    ("refresh", refresh),
    ("download", download),
    ("upload", upload),
    ("external_link", external_link),
    ("show", show),
    ("hide", hide),
    ("lock", lock),
    ("unlock", unlock),
    ("user", user),
    ("home", home),
    ("menu", menu),
    ("more", more),
    ("more_vertical", more_vertical),
    ("filter", filter),
    ("sort", sort),
    ("star", star),
    ("heart", heart),
    ("bell", bell),
    ("calendar", calendar),
    ("clock", clock),
    ("image", image),
    ("play", play),
    ("pause", pause),
    ("stop", stop),
    ("zoom_in", zoom_in),
    ("zoom_out", zoom_out),
    ("maximize", maximize),
    ("minimize", minimize),
    ("bold", bold),
    ("italic", italic),
    ("underline", underline),
    ("strikethrough", strikethrough),
    ("bulleted_list", bulleted_list),
    ("numbered_list", numbered_list),
    ("align_left", align_left),
    ("align_center", align_center),
    ("align_right", align_right),
    ("link", link),
    ("print", print),
    ("log_out", log_out),
    ("mail", mail),
    ("light", light),
    ("dark", dark),
    ("share", share),
    ("bookmark", bookmark),
    ("tag", tag),
    ("grip", grip),
    ("sidebar", sidebar),
    ("terminal", terminal),
    ("code", code),
];
