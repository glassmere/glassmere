//! Whether a window shows the high-contrast theme: the switch that says whether
//! the system's setting is followed, and the theme the system's answer makes.
//! The probe that asks the system is `system_motion`, as for reduced motion;
//! this is what the host does with its answer.

use crate::{
    reduced_motion::system_motion_switched_off,
    system_motion::{self, SystemContrast},
    wakeup::WakeHandle,
};
use glassmere_core::{Context, Theme};
use std::{
    ffi::OsStr,
    sync::atomic::{AtomicBool, Ordering},
};

/// Whether windows follow the system's high-contrast setting, see
/// [`follow_system_high_contrast`](crate::follow_system_high_contrast).
pub(crate) static FOLLOW_SYSTEM_CONTRAST: AtomicBool = AtomicBool::new(true);

/// The environment variable that, set to exactly `off`, keeps the system's
/// high-contrast setting from being asked or applied.
const SYSTEM_CONTRAST_VARIABLE: &str = "GLASSMERE_SYSTEM_CONTRAST";

/// Whether the system's setting is followed: `following` is the setting of
/// [`follow_system_high_contrast`](crate::follow_system_high_contrast) and
/// `variable` the environment variable.
fn system_contrast_followed(following: bool, variable: Option<&OsStr>) -> bool {
    following && !system_motion_switched_off(variable)
}

/// Whether the system's setting is followed now.
fn follows_system() -> bool {
    system_contrast_followed(
        FOLLOW_SYSTEM_CONTRAST.load(Ordering::Relaxed),
        std::env::var_os(SYSTEM_CONTRAST_VARIABLE).as_deref(),
    )
}

/// Asks the system in the background, unless it is not followed.
pub(crate) fn probe_system_contrast(wake: &WakeHandle) {
    if follows_system() {
        system_motion::refresh_contrast(wake);
    }
}

/// The generation of the system's answer and the theme that takes the
/// application's place: the high-contrast one, light or dark as the system's
/// contrast theme is, when `followed` and the system asks for it, none
/// otherwise. `read` is not called when the setting is not followed, so that
/// nothing is asked of the system.
fn contrast_theme(
    followed: bool,
    read: impl FnOnce() -> (usize, Option<SystemContrast>),
) -> (usize, Option<Theme>) {
    if !followed {
        return (0, None);
    }
    let (generation, system) = read();
    let theme = match system {
        Some(SystemContrast::Dark) => Some(Theme::high_contrast()),
        Some(SystemContrast::Light) => Some(Theme::high_contrast_light()),
        Some(SystemContrast::Off) | None => None,
    };
    (generation, theme)
}

/// What a window keeps of the system's high-contrast setting.
#[derive(Default)]
pub(crate) struct Contrast {
    /// The generation of the system's answer this window last took.
    seen: usize,
    /// The theme the window goes back to when the system stops asking for
    /// high contrast: set exactly while the high-contrast theme is shown.
    own: Option<Theme>,
}

impl Contrast {
    /// Takes the system's setting as it is known now: the high-contrast theme
    /// takes the window's place while the system asks for it, the light one
    /// or the dark one as its contrast theme is, and the window's own theme
    /// comes back when it stops. On Windows that is asking
    /// the system, so it is done when a window opens, gains focus or hears of
    /// a theme change, and not in every frame. It takes the context and not
    /// the window because its callers hold a borrow of the window state.
    pub(crate) fn take(&mut self, context: &mut Context) {
        self.take_from(context, follows_system(), system_motion::contrast_snapshot);
    }

    /// `take` for a setting that is `followed` or not, and the system's answer
    /// that `read` gives.
    fn take_from(
        &mut self,
        context: &mut Context,
        followed: bool,
        read: impl FnOnce() -> (usize, Option<SystemContrast>),
    ) {
        let (generation, shown) = contrast_theme(followed, read);
        self.seen = generation;
        match (shown, self.own.take()) {
            (Some(theme), None) => {
                self.own = Some(context.base_theme().clone());
                context.set_high_contrast(true);
                context.set_theme(theme);
            }
            // Shown already: the system may have gone from a dark contrast
            // theme to a light one, or back. A theme that is not new changes
            // nothing.
            (Some(theme), own) => {
                self.own = own;
                context.set_theme(theme);
            }
            (None, Some(own)) => {
                context.set_high_contrast(false);
                context.set_theme(own);
            }
            (None, None) => {}
        }
    }

    /// Takes the system's setting when the background probe found a new one
    /// since this window last took it.
    pub(crate) fn follow(&mut self, context: &mut Context) {
        if system_motion::contrast_generation() != self.seen {
            self.take(context);
        }
    }

    /// The window's own `theme` to show now: handed back unless the
    /// high-contrast theme is shown, when it is kept for later.
    pub(crate) fn keep(&mut self, theme: Theme) -> Option<Theme> {
        match &mut self.own {
            Some(own) => {
                *own = theme;
                None
            }
            None => Some(theme),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Contrast, FOLLOW_SYSTEM_CONTRAST, contrast_theme, system_contrast_followed, system_motion,
    };
    use crate::{follow_system_high_contrast, system_motion::SystemContrast};
    use glassmere_core::{Context, StyleSheet, Theme};
    use std::{ffi::OsStr, sync::atomic::Ordering};

    #[test]
    fn the_high_contrast_theme_is_shown_when_the_system_asks_and_the_application_follows() {
        for followed in [false, true] {
            for system in [
                None,
                Some(SystemContrast::Off),
                Some(SystemContrast::Dark),
                Some(SystemContrast::Light),
            ] {
                let mut asked = false;
                let (generation, theme) = contrast_theme(followed, || {
                    asked = true;
                    (4, system)
                });
                assert_eq!(asked, followed, "{followed} {system:?}");
                assert_eq!(generation, if followed { 4 } else { 0 });
                let shown = theme.map(|theme| theme.name);
                let expected = match system {
                    Some(SystemContrast::Dark) if followed => Some("high-contrast"),
                    Some(SystemContrast::Light) if followed => Some("high-contrast-light"),
                    _ => None,
                };
                assert_eq!(shown.as_deref(), expected, "{followed} {system:?}");
            }
        }
    }

    #[test]
    fn only_off_switches_the_system_off() {
        for following in [false, true] {
            for variable in [None, Some(""), Some("off"), Some("OFF"), Some("on")] {
                let followed = system_contrast_followed(following, variable.map(OsStr::new));
                assert_eq!(followed, following && variable != Some("off"));
            }
        }
    }

    #[test]
    fn the_setting_starts_on_and_can_be_switched() {
        // The only test that touches the setting: tests share the process.
        assert!(FOLLOW_SYSTEM_CONTRAST.load(Ordering::Relaxed));
        follow_system_high_contrast(false);
        assert!(!FOLLOW_SYSTEM_CONTRAST.load(Ordering::Relaxed));
        follow_system_high_contrast(true);
        assert!(FOLLOW_SYSTEM_CONTRAST.load(Ordering::Relaxed));
    }

    #[test]
    fn a_window_shows_the_theme_while_the_system_asks_and_its_own_after() {
        let mut context = Context::new();
        context.set_theme(Theme::light());
        let mut contrast = Contrast::default();

        // Not followed: nothing changes, whatever the system says.
        contrast.take_from(&mut context, false, || (1, Some(SystemContrast::Dark)));
        assert_eq!(context.theme().name, "light");
        assert!(!context.high_contrast());

        contrast.take_from(&mut context, true, || (2, Some(SystemContrast::Dark)));
        assert_eq!(contrast.seen, 2);
        assert_eq!(context.theme().name, "high-contrast");
        assert!(context.high_contrast());

        // Taken again, or the OS theme changing, leaves it shown; the OS
        // theme is kept for when it ends.
        contrast.take_from(&mut context, true, || (2, Some(SystemContrast::Dark)));
        assert_eq!(contrast.keep(Theme::dark()), None);
        assert_eq!(context.theme().name, "high-contrast");

        contrast.take_from(&mut context, true, || (3, Some(SystemContrast::Off)));
        assert_eq!(context.theme().name, "dark");
        assert!(!context.high_contrast());
        assert_eq!(contrast.keep(Theme::light()).unwrap().name, "light");
    }

    #[test]
    fn a_window_follows_the_system_from_a_dark_contrast_theme_to_a_light_one() {
        let mut context = Context::new();
        let mut contrast = Contrast::default();
        contrast.take_from(&mut context, true, || (1, Some(SystemContrast::Light)));
        assert_eq!(context.theme().name, "high-contrast-light");
        assert!(context.high_contrast());

        // The system changes theme without ever turning contrast off.
        contrast.take_from(&mut context, true, || (2, Some(SystemContrast::Dark)));
        assert_eq!(context.theme().name, "high-contrast");
        contrast.take_from(&mut context, true, || (3, Some(SystemContrast::Light)));
        assert_eq!(context.theme().name, "high-contrast-light");

        // The theme it goes back to is the one it had before the first.
        contrast.take_from(&mut context, true, || (4, Some(SystemContrast::Off)));
        assert_eq!(context.theme().name, "dark");
        assert!(!context.high_contrast());
    }

    #[test]
    fn a_window_that_stops_following_goes_back_to_its_own_theme() {
        let mut context = Context::new();
        let mut contrast = Contrast::default();
        contrast.take_from(&mut context, true, || (1, Some(SystemContrast::Dark)));
        assert!(context.high_contrast());
        contrast.take_from(&mut context, false, || unreachable!("not asked"));
        assert_eq!(context.theme().name, "dark");
        assert!(!context.high_contrast());
    }

    /// The theme put back is the one the style sheet was applied to, so a
    /// sheet replaced afterwards still gives back the tokens it leaves out.
    #[test]
    fn the_theme_a_window_gets_back_does_not_keep_the_style_sheets_tokens() {
        let mut context = Context::new();
        context.set_stylesheet(StyleSheet::parse("token accent #ff00ff").unwrap());
        let mut contrast = Contrast::default();
        contrast.take_from(&mut context, true, || (1, Some(SystemContrast::Dark)));
        contrast.take_from(&mut context, true, || (2, None));
        assert_ne!(context.theme().accent, Theme::dark().accent);
        context.set_stylesheet(StyleSheet::default());
        assert_eq!(context.theme().accent, Theme::dark().accent);
    }

    /// Which answer the host has is the machine's, and a CI host has none to
    /// give: the arms of the answer are the tests above's, and this one reads
    /// the live answer into a window and sees that it agrees with it. Reading
    /// is all this does; nothing here changes a setting.
    #[test]
    fn a_window_takes_the_live_answer_of_the_system_it_runs_on() {
        let (generation, system) = system_motion::contrast_snapshot();
        let mut context = Context::new();
        let mut contrast = Contrast::default();
        contrast.take_from(&mut context, true, system_motion::contrast_snapshot);
        assert_eq!(contrast.seen, generation);
        let asks = matches!(system, Some(SystemContrast::Dark | SystemContrast::Light));
        assert_eq!(context.high_contrast(), asks, "{system:?}");
        assert_eq!(context.theme().name.starts_with("high-contrast"), asks);
    }
}
