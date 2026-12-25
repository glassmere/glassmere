//! `AppOptions::window_state`: the main window's size, position and maximized
//! state, kept in a small text file between runs, so the window opens where
//! the user left it.
use std::path::Path;

const HEADER: &str = "glassmere-window v1";

/// Where the main window was when it closed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Remembered {
    /// The outer top-left corner, in physical pixels, where the system told
    /// it: Wayland does not.
    pub(crate) position: Option<(i32, i32)>,
    /// The inner size, in logical pixels, of the window as it was before it
    /// was maximized, if it was.
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) maximized: bool,
}

impl Remembered {
    fn format(&self) -> String {
        let position = self
            .position
            .map_or_else(String::new, |(x, y)| format!("x={x}\ny={y}\n"));
        format!(
            "{HEADER}\n{position}width={}\nheight={}\nmaximized={}\n",
            self.width, self.height, self.maximized
        )
    }

    /// `None` for a file that is not one of these, or holds a size that
    /// could not be a window's, so a damaged file opens the window as if
    /// there were none.
    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()?.trim() != HEADER {
            return None;
        }
        let (mut x, mut y, mut width, mut height, mut maximized) = (None, None, None, None, false);
        for line in lines {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match name.trim() {
                "x" => x = value.parse().ok(),
                "y" => y = value.parse().ok(),
                "width" => width = value.parse::<f32>().ok(),
                "height" => height = value.parse::<f32>().ok(),
                "maximized" => maximized = value == "true",
                // A later version may write more; this one reads what it knows.
                _ => {}
            }
        }
        let sensible = |side: f32| side.is_finite() && (1.0..=100_000.0).contains(&side);
        let (width, height) = (
            width.filter(|w| sensible(*w))?,
            height.filter(|h| sensible(*h))?,
        );
        Some(Self {
            position: x.zip(y),
            width,
            height,
            maximized,
        })
    }
}

/// What the file holds, or `None` when it is missing, unreadable or damaged.
pub(crate) fn load(path: &Path) -> Option<Remembered> {
    Remembered::parse(&std::fs::read_to_string(path).ok()?)
}

/// Writes the file, creating its directory, through a temporary file beside
/// it so that a crash midway leaves the last one whole.
pub(crate) fn save(path: &Path, remembered: &Remembered) -> std::io::Result<()> {
    if let Some(directory) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(directory)?;
    }
    write_atomically(path, &remembered.format())
}

/// Writes `text` to a temporary file beside `path` and renames it over
/// `path`, so that a crash midway leaves the last file whole.
pub(crate) fn write_atomically(path: &Path, text: &str) -> std::io::Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    // One per process, so that two instances closing at once do not write
    // the same temporary file.
    temporary.push(format!(".{}.tmp", std::process::id()));
    let written = std::fs::write(&temporary, text).and_then(|()| std::fs::rename(&temporary, path));
    if written.is_err() {
        // Named after this process, so no later write would take it over.
        #[expect(
            clippy::let_underscore_must_use,
            reason = "cleanup after a failed write; that error is returned"
        )]
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

/// A screen's rectangle, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Screen {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// Whether a window whose corner was at `(x, y)` can be reached on one of
/// these screens: the strip along the top of the window, where its title
/// bar is, has to lie mostly on one of them. A screen that was unplugged, or
/// moved in the arrangement, leaves the window to the system instead.
pub(crate) fn on_a_screen(x: i32, y: i32, screens: impl IntoIterator<Item = Screen>) -> bool {
    // A grip 100 by 30 pixels near the corner: enough to drag the window by.
    let (grip_x, grip_y) = (i64::from(x) + 50, i64::from(y) + 15);
    screens.into_iter().any(|screen| {
        let (left, top) = (i64::from(screen.x), i64::from(screen.y));
        (left..left + i64::from(screen.width)).contains(&grip_x)
            && (top..top + i64::from(screen.height)).contains(&grip_y)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Remembered {
        Remembered {
            position: Some((-1200, 40)),
            width: 1024.5,
            height: 700.0,
            maximized: true,
        }
    }

    #[test]
    fn a_saved_window_reads_back_as_it_was() {
        assert_eq!(Remembered::parse(&sample().format()), Some(sample()));
    }

    #[test]
    fn a_damaged_or_foreign_file_is_not_used() {
        assert_eq!(Remembered::parse(""), None);
        assert_eq!(Remembered::parse("x=1\ny=2\nwidth=3\nheight=4\n"), None);
        let text = sample().format();
        assert_eq!(
            Remembered::parse(&text.replace("width=1024.5", "width=NaN")),
            None
        );
        assert_eq!(
            Remembered::parse(&text.replace("height=700", "height=0")),
            None
        );
    }

    #[test]
    fn a_window_whose_position_was_not_known_keeps_its_size() {
        let unplaced = Remembered {
            position: None,
            ..sample()
        };
        assert_eq!(Remembered::parse(&unplaced.format()), Some(unplaced));
        let text = sample().format().replace("x=-1200\n", "");
        assert_eq!(Remembered::parse(&text), Some(unplaced));
    }

    #[test]
    fn lines_it_does_not_know_are_skipped() {
        let text = sample().format() + "monitor=DP-1\nnot a pair\n";
        assert_eq!(Remembered::parse(&text), Some(sample()));
    }

    #[test]
    fn the_file_is_written_with_its_directory_and_read_back() {
        let directory =
            std::env::temp_dir().join(format!("glassmere-window-memory-{}", std::process::id()));
        let path = directory.join("nested").join("window");
        save(&path, &sample()).unwrap();
        assert_eq!(load(&path), Some(sample()));
        let changed = Remembered {
            maximized: false,
            ..sample()
        };
        save(&path, &changed).unwrap();
        assert_eq!(load(&path), Some(changed));
        std::fs::remove_dir_all(&directory).unwrap();
        assert_eq!(load(&path), None);
    }

    #[test]
    fn a_file_written_atomically_leaves_no_temporary_file_and_replaces_the_last() {
        let directory =
            std::env::temp_dir().join(format!("glassmere-atomic-write-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("state");
        write_atomically(&path, "first").unwrap();
        write_atomically(&path, "second").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
        let names: Vec<_> = std::fs::read_dir(&directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["state"]);
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// A write that fails midway leaves the last file whole: here it fails to
    /// make its temporary file, so the file itself is never opened for writing.
    #[test]
    fn a_write_that_cannot_make_its_temporary_file_leaves_the_last_file_whole() {
        let directory =
            std::env::temp_dir().join(format!("glassmere-atomic-fail-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("state");
        write_atomically(&path, "last").unwrap();
        let temporary = directory.join(format!("state.{}.tmp", std::process::id()));
        std::fs::create_dir(&temporary).unwrap();
        assert!(write_atomically(&path, "next").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "last");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_write_that_cannot_replace_the_file_leaves_no_temporary_file() {
        let directory =
            std::env::temp_dir().join(format!("glassmere-atomic-held-{}", std::process::id()));
        // A directory with something in it cannot be renamed over.
        let path = directory.join("state");
        std::fs::create_dir_all(path.join("held")).unwrap();
        assert!(write_atomically(&path, "next").is_err());
        let temporary = directory.join(format!("state.{}.tmp", std::process::id()));
        assert!(!temporary.exists());
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_window_off_every_screen_is_left_to_the_system() {
        let screens = [
            Screen {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            Screen {
                x: -1280,
                y: 0,
                width: 1280,
                height: 1024,
            },
        ];
        assert!(on_a_screen(100, 100, screens));
        assert!(on_a_screen(-1200, 40, screens));
        // Beyond the right edge, and on a screen that is gone.
        assert!(!on_a_screen(1900, 100, screens));
        assert!(!on_a_screen(3000, 100, screens));
        // Its title bar above the top of every screen.
        assert!(!on_a_screen(100, -40, screens));
        assert!(!on_a_screen(100, 100, []));
    }
}
