//! A menu in a window's own menu bar.
//!
//! muda builds the menu and answers it: attaching one to a window subclasses
//! the window, so that choosing an item sends `muda::MenuEvent`, and draws
//! the bar dark when asked. Attaching and detaching take a raw `HWND`, which
//! is why they are here and not in the host.

use muda::{Menu, MenuTheme};
use windows_sys::{
    Wdk::System::SystemServices::RtlGetVersion,
    Win32::{
        Foundation::HWND,
        System::{
            LibraryLoader::{GetProcAddress, LoadLibraryA},
            SystemInformation::OSVERSIONINFOW,
        },
        UI::WindowsAndMessaging::IsWindow,
    },
};

/// A menu shown in a window's menu bar. Dropping it takes the bar away.
pub struct MenuBar {
    window: isize,
    menu: Menu,
    dark: bool,
}

/// The first build of Windows 10 (1903) where uxtheme's ordinals 135 and 136
/// are `SetPreferredAppMode` and `FlushMenuThemes`. Build 1809 has 135 as
/// `AllowDarkModeForApp(BOOL)`, which would take 2 and 3 as true.
const FIRST_BUILD_WITH_POPUP_MODE: u32 = 18362;

/// Whether this build of Windows has the two uxtheme functions `popups` calls.
fn popups_supported(build: u32) -> bool {
    build >= FIRST_BUILD_WITH_POPUP_MODE
}

/// The build number of the running Windows, from `RtlGetVersion`, which says
/// the truth to a process without a compatibility manifest where
/// `GetVersionEx` does not.
fn windows_build() -> Option<u32> {
    // SAFETY: `OSVERSIONINFOW` is plain integers and an array of integers, for
    // which all zeroes is a value.
    let mut info: OSVERSIONINFOW = unsafe { std::mem::zeroed() };
    info.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
    // SAFETY: `info` is a live local with its size set, which is all the call
    // needs; it only writes into it.
    let status = unsafe { RtlGetVersion(&raw mut info) };
    (status == 0).then_some(info.dwBuildNumber)
}

/// Makes the menus the window opens, its bar's dropdowns among them, dark or
/// light. muda draws only the bar; Windows draws the dropdowns, and does so
/// dark only for a process that asked to be, through two functions uxtheme
/// exports by ordinal alone. A Windows older than `FIRST_BUILD_WITH_POPUP_MODE`
/// keeps its dropdowns as they are.
fn popups(dark: bool) {
    // `SetPreferredAppMode`: 2 forces dark, 3 forces light.
    type SetPreferredAppMode = unsafe extern "system" fn(i32) -> i32;
    type FlushMenuThemes = unsafe extern "system" fn();
    if !windows_build().is_some_and(popups_supported) {
        return;
    }
    // SAFETY: the name is a NUL-terminated string; uxtheme is part of every
    // Windows this runs on, and a missing one gives a null handle.
    let uxtheme = unsafe { LoadLibraryA(c"uxtheme.dll".as_ptr().cast()) };
    if uxtheme.is_null() {
        return;
    }
    // SAFETY: from `FIRST_BUILD_WITH_POPUP_MODE` on, which was checked above,
    // ordinals 135 and 136 are these two functions with the signatures above;
    // a uxtheme that exports neither gives `None`. The library stays loaded
    // for the life of the process.
    unsafe {
        let set = GetProcAddress(uxtheme, 135 as *const u8);
        let flush = GetProcAddress(uxtheme, 136 as *const u8);
        if let (Some(set), Some(flush)) = (set, flush) {
            let set: SetPreferredAppMode = std::mem::transmute(set);
            let flush: FlushMenuThemes = std::mem::transmute(flush);
            set(if dark { 2 } else { 3 });
            flush();
        }
    }
}

fn theme(dark: bool) -> MenuTheme {
    if dark {
        MenuTheme::Dark
    } else {
        MenuTheme::Light
    }
}

/// Puts `menu` in the menu bar of `window`, dark or light as asked. `window`
/// is a `HWND` as `raw-window-handle` reports it, of a window on the calling
/// thread. `None` when Windows or muda would not take it.
#[must_use]
pub fn attach_menu(window: isize, menu: Menu, dark: bool) -> Option<MenuBar> {
    // SAFETY: `IsWindow` takes any value and says whether it is a window.
    if unsafe { IsWindow(window as HWND) } == 0 {
        return None;
    }
    // SAFETY: `window` was just seen to be a live window, and the host calls
    // from the thread that owns it and the menu. The menu stays attached
    // only as long as the `MenuBar` holds it: `Drop` detaches it first.
    let attached = unsafe { menu.init_for_hwnd_with_theme(window, theme(dark)) };
    match attached {
        Ok(()) => {
            popups(dark);
            Some(MenuBar { window, menu, dark })
        }
        Err(_) => None,
    }
}

impl MenuBar {
    /// Draws the bar dark or light. Nothing happens when it already is.
    pub fn set_dark(&mut self, dark: bool) {
        if self.dark == dark {
            return;
        }
        self.dark = dark;
        // SAFETY: the window was attached to this menu in `attach_menu` and
        // is detached only in `drop`, so it is still the one `init_for_hwnd`
        // took; a window that has been destroyed since is refused by
        // `IsWindow`.
        if unsafe { IsWindow(self.window as HWND) } != 0 {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a menu bar that cannot be themed keeps its colours"
            )]
            // SAFETY: still a live window, the one this menu was attached to
            // in `attach_menu`, on the thread that owns it.
            let _ = unsafe { self.menu.set_theme_for_hwnd(self.window, theme(dark)) };
            popups(dark);
        }
    }
}

impl Drop for MenuBar {
    fn drop(&mut self) {
        // A window that is gone took its menu bar with it, and has nothing
        // left to detach from.
        // SAFETY: `IsWindow` takes any value and says whether it is a window.
        if unsafe { IsWindow(self.window as HWND) } != 0 {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "the window is going away, so there is nothing to undo"
            )]
            // SAFETY: still a live window, the one this menu was attached to
            // in `attach_menu`; the menu is dropped only after this.
            let _ = unsafe { self.menu.remove_for_hwnd(self.window) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{popups_supported, windows_build};

    #[test]
    fn the_popup_functions_are_used_from_1903_and_not_from_1809() {
        assert!(
            !popups_supported(17763),
            "1809: ordinal 135 is another function"
        );
        assert!(!popups_supported(18361));
        assert!(popups_supported(18362), "1903");
        assert!(popups_supported(22631));
    }

    #[test]
    fn the_running_windows_has_a_build_number() {
        // Windows 10 1507 was build 10240; nothing older runs Rust.
        assert!(windows_build().is_some_and(|build| build >= 10240));
    }
}
