//! How the program that started this one asked for its first window to be
//! shown: a shortcut set to "Run: Minimized", `start /min`, a scheduled task.
//! Only Windows has such a request; elsewhere nothing is asked.

use winit::window::WindowAttributes;

/// What a launcher asked of the first window, as the ways it differs from what
/// the application does on its own. The default asks for nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct StartupShow {
    /// Open without taking the foreground.
    pub(super) inactive: bool,
    /// Minimize the window once it is shown.
    pub(super) minimized: bool,
    /// Open maximized.
    pub(super) maximized: bool,
}

impl StartupShow {
    /// What the program that started this one asked, or nothing.
    pub(super) fn requested() -> Self {
        #[cfg(windows)]
        {
            glassmere_win32::startup_show_command()
                .map(Self::from_command)
                .unwrap_or_default()
        }
        #[cfg(not(windows))]
        {
            Self::default()
        }
    }

    /// What an `SW_*` command asks for. `SW_HIDE` is read as no request: a
    /// window the application means to show is not kept from the user because
    /// a launcher wanted its own window hidden, which is what programs that
    /// start others in the background pass it for.
    #[cfg(any(windows, test))]
    fn from_command(command: i32) -> Self {
        const SW_SHOWMINIMIZED: i32 = 2;
        const SW_SHOWMAXIMIZED: i32 = 3;
        const SW_SHOWNOACTIVATE: i32 = 4;
        const SW_MINIMIZE: i32 = 6;
        const SW_SHOWMINNOACTIVE: i32 = 7;
        const SW_SHOWNA: i32 = 8;
        const SW_FORCEMINIMIZE: i32 = 11;
        let (inactive, minimized, maximized) = match command {
            SW_SHOWNOACTIVATE | SW_SHOWNA => (true, false, false),
            SW_SHOWMINNOACTIVE => (true, true, false),
            SW_SHOWMINIMIZED | SW_MINIMIZE | SW_FORCEMINIMIZE => (false, true, false),
            SW_SHOWMAXIMIZED => (false, false, true),
            _ => (false, false, false),
        };
        Self {
            inactive,
            minimized,
            maximized,
        }
    }

    /// The attributes of the window with what the launcher asked of how it
    /// opens. `minimized` is not among them: only a shown window can be.
    pub(super) fn apply(self, mut attributes: WindowAttributes) -> WindowAttributes {
        if self.inactive {
            attributes = attributes.with_active(false);
        }
        if self.maximized {
            attributes = attributes.with_maximized(true);
        }
        attributes
    }
}

#[cfg(test)]
mod tests {
    use super::StartupShow;
    use winit::window::Window;

    const SHOW: StartupShow = StartupShow {
        inactive: false,
        minimized: false,
        maximized: false,
    };

    #[test]
    fn the_commands_that_show_a_window_without_activating_it_ask_for_that_alone() {
        let inactive = StartupShow {
            inactive: true,
            ..SHOW
        };
        // SW_SHOWNOACTIVATE and SW_SHOWNA.
        assert_eq!(StartupShow::from_command(4), inactive);
        assert_eq!(StartupShow::from_command(8), inactive);
    }

    #[test]
    fn the_commands_that_minimize_ask_for_a_minimized_window() {
        let minimized = StartupShow {
            minimized: true,
            ..SHOW
        };
        // SW_SHOWMINIMIZED, SW_MINIMIZE and SW_FORCEMINIMIZE.
        for command in [2, 6, 11] {
            assert_eq!(StartupShow::from_command(command), minimized, "{command}");
        }
        // SW_SHOWMINNOACTIVE: minimized, and not to be brought to the front.
        assert_eq!(
            StartupShow::from_command(7),
            StartupShow {
                inactive: true,
                minimized: true,
                ..SHOW
            }
        );
    }

    #[test]
    fn show_maximized_asks_for_a_maximized_window() {
        // SW_SHOWMAXIMIZED.
        assert_eq!(
            StartupShow::from_command(3),
            StartupShow {
                maximized: true,
                ..SHOW
            }
        );
    }

    #[test]
    fn the_other_commands_leave_the_window_as_the_application_would_open_it() {
        // SW_HIDE, SW_SHOWNORMAL, SW_SHOW, SW_RESTORE, SW_SHOWDEFAULT, and
        // values Windows does not define.
        for command in [0, 1, 5, 9, 10, 12, 100, -1, i32::MAX] {
            assert_eq!(StartupShow::from_command(command), SHOW, "{command}");
        }
    }

    #[test]
    fn what_was_asked_reaches_the_window_attributes_and_nothing_else_does() {
        let plain = Window::default_attributes();
        let kept = SHOW.apply(Window::default_attributes());
        assert_eq!(
            (kept.active, kept.maximized),
            (plain.active, plain.maximized)
        );
        assert!(kept.active && !kept.maximized);

        let inactive = StartupShow::from_command(4).apply(Window::default_attributes());
        assert!(!inactive.active && !inactive.maximized);
        let maximized = StartupShow::from_command(3).apply(Window::default_attributes());
        assert!(maximized.active && maximized.maximized);
        // Minimizing waits for the window to be shown.
        let minimized = StartupShow::from_command(6).apply(Window::default_attributes());
        assert!(minimized.active && !minimized.maximized);
        // A window that was to open maximized stays so.
        let kept = SHOW.apply(Window::default_attributes().with_maximized(true));
        assert!(kept.maximized);
    }
}
