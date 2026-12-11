//! The operating system's reduced-motion preference and high-contrast setting,
//! and how a window finds out that the answer changed. Windows asks the system
//! on the spot. Linux and the BSDs ask `gsettings` on a background thread and
//! keep the answer; its generation changes whenever the answer does, and the
//! thread then wakes the event loop. Elsewhere there is no preference.

/// What the system's high-contrast setting asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(any(
        windows,
        all(
            unix,
            not(any(target_os = "macos", target_os = "ios", target_os = "android"))
        )
    )),
    allow(
        dead_code,
        reason = "no platform query builds one here; only the tests do"
    )
)]
pub(crate) enum SystemContrast {
    /// No contrast theme.
    Off,
    /// A contrast theme on a dark ground.
    Dark,
    /// A contrast theme on a light ground, such as High Contrast White.
    Light,
}

#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
mod gsettings;
#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
pub(crate) use gsettings::{
    contrast_generation, contrast_snapshot, generation, refresh, refresh_contrast, refresh_text,
    snapshot, text_generation, text_snapshot,
};

#[cfg(not(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
)))]
mod elsewhere {
    use super::SystemContrast;

    /// The generation of the answer and the answer itself.
    #[cfg(windows)]
    pub(crate) fn snapshot() -> (usize, Option<bool>) {
        (0, glassmere_win32::animations_disabled())
    }

    /// No platform query exists here: no preference.
    #[cfg(not(windows))]
    pub(crate) fn snapshot() -> (usize, Option<bool>) {
        (0, None)
    }

    /// The answer is asked for on the spot, so it never turns out newer.
    pub(crate) fn generation() -> usize {
        0
    }

    pub(crate) fn refresh(_wake: &crate::wakeup::WakeHandle) {}

    /// Windows' text size (Settings, Accessibility, Text size), read on the
    /// spot: the host asks when a window opens and when one gains focus.
    #[cfg(windows)]
    pub(crate) fn text_snapshot() -> (usize, Option<f32>) {
        (0, glassmere_win32::text_scale())
    }

    /// macOS has no setting for the size of all text.
    #[cfg(not(windows))]
    pub(crate) fn text_snapshot() -> (usize, Option<f32>) {
        (0, None)
    }

    /// Read on the spot, so never newer.
    pub(crate) fn text_generation() -> usize {
        0
    }

    pub(crate) fn refresh_text(_wake: &crate::wakeup::WakeHandle) {}

    /// Whether a contrast theme is on in Windows, and if so whether its window
    /// colour is a light one, read on the spot like the animation setting.
    #[cfg(windows)]
    pub(crate) fn contrast_snapshot() -> (usize, Option<SystemContrast>) {
        let contrast = glassmere_win32::high_contrast().map(|on| match on {
            false => SystemContrast::Off,
            true if glassmere_win32::high_contrast_is_light() => SystemContrast::Light,
            true => SystemContrast::Dark,
        });
        (0, contrast)
    }

    /// macOS has a setting, but reading it takes calls this crate does not
    /// make.
    #[cfg(not(windows))]
    pub(crate) fn contrast_snapshot() -> (usize, Option<SystemContrast>) {
        (0, None)
    }

    /// Read on the spot, so never newer.
    pub(crate) fn contrast_generation() -> usize {
        0
    }

    pub(crate) fn refresh_contrast(_wake: &crate::wakeup::WakeHandle) {}

    #[cfg(test)]
    mod tests {
        use super::{contrast_generation, contrast_snapshot, generation, snapshot};

        #[test]
        fn a_platform_without_a_probe_never_reports_a_newer_answer() {
            assert_eq!(generation(), 0);
            assert_eq!(snapshot().0, 0);
            assert_eq!(contrast_generation(), 0);
            assert_eq!(contrast_snapshot().0, 0);
            #[cfg(not(windows))]
            assert_eq!(snapshot().1, None);
            #[cfg(not(windows))]
            assert_eq!(contrast_snapshot().1, None);
        }
    }
}
#[cfg(not(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
)))]
pub(crate) use elsewhere::{
    contrast_generation, contrast_snapshot, generation, refresh, refresh_contrast, refresh_text,
    snapshot, text_generation, text_snapshot,
};
