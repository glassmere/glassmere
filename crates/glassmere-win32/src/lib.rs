//! What Windows will only tell a window procedure.
//!
//! A window that draws its own title bar has to answer `WM_NCHITTEST` with
//! `HTMAXBUTTON` over its maximize button, or Windows 11 will not offer the
//! snap layouts flyout when the pointer rests there. That message is *sent*,
//! not posted, so no message loop can answer it: only the window procedure
//! can, and reaching it means subclassing.
//!
//! This is the one crate in the workspace that uses unsafe code, and most of
//! it is this: one procedure, a shared rectangle it reads, and a list of what
//! it saw. Everything it learns is handed back as ordinary events for the
//! framework to deal with in its usual way. It also registers the name
//! Windows shows beside an application's notifications, and with the `menu`
//! feature it puts a menu in a window's menu bar, which takes a raw window
//! handle.
#![cfg(windows)]
#![warn(missing_docs)]
// Every `unsafe` block says why it is sound in a `// SAFETY:` comment.
#![deny(clippy::undocumented_unsafe_blocks)]

#[cfg(feature = "menu")]
mod menu;
#[cfg(feature = "menu")]
pub use menu::{MenuBar, attach_menu};

use std::ptr::null_mut;
use std::sync::{Arc, Mutex};
use windows_sys::Win32::{
    Foundation::{ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{
        Dwm::DwmExtendFrameIntoClientArea,
        Gdi::{
            COLOR_WINDOW, CreateSolidBrush, DeleteObject, FillRect, GdiFlush, GetDC,
            GetMonitorInfoW, GetSysColor, HMONITOR, MONITORINFO, ReleaseDC, ScreenToClient,
        },
    },
    System::{
        Registry::{
            HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
            RegSetKeyValueW,
        },
        Threading::{GetStartupInfoW, STARTF_USESHOWWINDOW, STARTUPINFOW},
    },
    UI::Controls::MARGINS,
    UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        HiDpi::AdjustWindowRectExForDpi,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            ASFW_ANY, AllowSetForegroundWindow, GetClientRect, GetCursorPos, HTCLOSE, HTMAXBUTTON,
            HTMINBUTTON, IsWindowVisible, SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST,
            SystemParametersInfoW, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN,
            WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WS_EX_WINDOWEDGE, WS_OVERLAPPEDWINDOW,
        },
    },
};

/// What the window procedure saw over the caption buttons. The framework
/// does not hear of it otherwise: while the buttons are part of the caption
/// as far as Windows is concerned, no ordinary mouse message arrives there.
/// Windows shows their tooltips and offers its layouts over the maximize
/// button, but does not press the buttons of a window without its own
/// caption, so presses are handed on for the framework's buttons to act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CaptionInput {
    /// The pointer is over a button, at this point in client pixels.
    Hover(i32, i32),
    /// Windows sent `WM_NCMOUSELEAVE` to the window: the pointer left the
    /// non-client area it was tracking. Every such message is reported,
    /// whether or not the pointer had been over a button.
    Left,
    /// The left mouse button went down over a button the application placed
    /// (a double click sends one more of these), at this point in client
    /// pixels. Windows does not see the press.
    Down(i32, i32),
    /// The left mouse button came up over a button the application placed, at
    /// this point in client pixels. Windows does not see it.
    Up(i32, i32),
}

/// A button in client pixels: left, top, right, bottom.
type Button = (i32, i32, i32, i32);

/// What Windows calls each caption button, in the order `Shared` keeps them.
const HITS: [u32; 3] = [HTMINBUTTON, HTMAXBUTTON, HTCLOSE];

#[derive(Default)]
struct Shared {
    /// Minimize, maximize and close.
    buttons: Mutex<[Option<Button>; 3]>,
    seen: Mutex<Vec<CaptionInput>>,
}

impl Shared {
    /// The caption button at a point, as Windows names it.
    fn hit(&self, x: i32, y: i32) -> Option<u32> {
        let buttons = self.buttons.lock().ok()?;
        buttons.iter().zip(HITS).find_map(|(button, hit)| {
            button
                .is_some_and(|(left, top, right, bottom)| {
                    x >= left && x < right && y >= top && y < bottom
                })
                .then_some(hit)
        })
    }

    fn set(&self, index: usize, button: Option<Button>) {
        if let Ok(mut held) = self.buttons.lock() {
            held[index] = button;
        }
    }

    fn saw(&self, event: CaptionInput) {
        if let Ok(mut seen) = self.seen.lock() {
            seen.push(event);
        }
    }
}

/// A window whose caption buttons Windows knows about. Dropping it puts the
/// window back the way it was.
pub struct Caption {
    window: HWND,
    shared: Arc<Shared>,
}

/// Whether the user has switched off animations in Windows (Settings,
/// Accessibility, Visual effects), `Some(true)` meaning they have. `None`
/// when Windows would not say.
#[must_use]
pub fn animations_disabled() -> Option<bool> {
    let mut enabled: i32 = 1;
    // SAFETY: for `SPI_GETCLIENTAREAANIMATION`, `pvParam` points to a `BOOL`
    // that Windows writes; `enabled` is one and outlives the call.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        )
    } != 0;
    read.then_some(enabled == 0)
}

/// Whether a contrast theme is on in Windows (Settings, Accessibility,
/// Contrast themes), `Some(true)` meaning it is. `None` when Windows would
/// not say.
#[must_use]
pub fn high_contrast() -> Option<bool> {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        dwFlags: 0,
        lpszDefaultScheme: null_mut(),
    };
    // SAFETY: for `SPI_GETHIGHCONTRAST`, `pvParam` points to a
    // `HIGHCONTRASTW` that Windows writes and `uiParam` is its size;
    // `contrast` is one, with `cbSize` set, and outlives the call. The scheme
    // name is not asked for: the null pointer is left alone.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size_of::<HIGHCONTRASTW>() as u32,
            (&raw mut contrast).cast(),
            0,
        )
    } != 0;
    read.then_some(contrast_is_on(contrast.dwFlags))
}

/// Whether the flags `SPI_GETHIGHCONTRAST` gave say a contrast theme is on.
fn contrast_is_on(flags: u32) -> bool {
    flags & HCF_HIGHCONTRASTON != 0
}

/// Whether the window colour of the system's colours is a light one. While
/// [`high_contrast`] is on that tells a light contrast theme (High Contrast
/// White, Desert) from a dark one (High Contrast Black, Aquatic, Dusk, Night
/// sky). Without a contrast theme it is the colour of the ordinary one, which
/// says nothing about light or dark.
#[must_use]
pub fn high_contrast_is_light() -> bool {
    // SAFETY: `GetSysColor` takes an index and returns a colour; it reads no
    // memory of ours, and `COLOR_WINDOW` is one of the indexes it knows.
    is_light(unsafe { GetSysColor(COLOR_WINDOW) })
}

/// Whether a `COLORREF` (`0x00BBGGRR`) is nearer white than black, by the
/// weights of its luma.
fn is_light(colour: u32) -> bool {
    let [red, green, blue, _] = colour.to_le_bytes();
    let luma = u32::from(red) * 299 + u32::from(green) * 587 + u32::from(blue) * 114;
    luma >= 128 * 1000
}

/// The size of text the user chose in Windows (Settings, Accessibility,
/// Text size) as a factor: 1.0 to 2.25. `None` when it was never changed,
/// which leaves no value in the registry, or cannot be read.
pub fn text_scale() -> Option<f32> {
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let key = wide(r"Software\Microsoft\Accessibility");
    let value = wide("TextScaleFactor");
    let mut percent: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: `key` and `value` are NUL-terminated and outlive the call;
    // `percent` is a DWORD that Windows writes and `size` says its size.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut percent as *mut u32).cast(),
            &mut size,
        )
    } == ERROR_SUCCESS;
    (read && (100..=225).contains(&percent)).then(|| percent as f32 / 100.0)
}

/// How the program that started this one asked for its first window to be
/// shown, as an `SW_*` value (`SW_SHOWMINNOACTIVE` for a shortcut set to run
/// minimized, say), or `None` when it asked for nothing. A window library
/// that creates and shows its windows itself does not read it, so the host
/// does.
#[must_use]
pub fn startup_show_command() -> Option<i32> {
    let mut info = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..STARTUPINFOW::default()
    };
    // SAFETY: `GetStartupInfoW` writes one `STARTUPINFOW` through the pointer;
    // `info` is one, with `cb` set, and outlives the call. The string pointers
    // it fills in are not read.
    unsafe { GetStartupInfoW(&raw mut info) };
    (info.dwFlags & STARTF_USESHOWWINDOW != 0).then(|| i32::from(info.wShowWindow))
}

/// Lets any process bring its window to the front while this one is in
/// front, as a start that hands itself to a running instance does.
pub fn allow_foreground() {
    // SAFETY: takes a process id by value and touches no memory of ours.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

/// Gives a window without the system's frame the system's shadow, by
/// extending the frame one pixel into the bottom of the client area. Only the
/// bottom, because a frame reaching into the top is where Windows looks for a
/// caption and stops offering its layouts over the maximize button.
pub fn frame_shadow(window: isize) {
    let margins = MARGINS {
        cxLeftWidth: 0,
        cxRightWidth: 0,
        cyTopHeight: 0,
        cyBottomHeight: 1,
    };
    // SAFETY: `margins` is a live local, and a window handle that is no
    // longer valid only makes the call fail.
    unsafe { DwmExtendFrameIntoClientArea(window as HWND, &raw const margins) };
}

/// Runs `show`, which shows `window`, and fills the window with `colour` from
/// the first message it hears as a shown one, while `show` is still running.
/// Until its first picture it then has that colour rather than white or black.
pub fn show_filled(window: isize, [red, green, blue]: [u8; 3], show: impl FnOnce()) {
    const ID: usize = 0x676c;
    let colour = u32::from(red) | u32::from(green) << 8 | u32::from(blue) << 16;
    let window = window as HWND;
    // SAFETY: the procedure is given no pointer, only the colour, and is
    // removed before this returns. A window handle that is no longer valid
    // only makes the calls fail.
    unsafe { SetWindowSubclass(window, Some(fill_shown), ID, colour as usize) };
    show();
    // SAFETY: as above.
    unsafe { RemoveWindowSubclass(window, Some(fill_shown), ID) };
}

/// The window procedure of [`show_filled`].
unsafe extern "system" fn fill_shown(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    colour: usize,
) -> LRESULT {
    let mut area = RECT::default();
    // SAFETY: Windows calls this with its window; `area` is a live local, and
    // the context and the brush are released by the call that took them.
    unsafe {
        if IsWindowVisible(window) != 0 {
            let context = GetDC(window);
            if !context.is_null() {
                let brush = CreateSolidBrush(colour as u32);
                if GetClientRect(window, &raw mut area) != 0 {
                    FillRect(context, &raw const area, brush);
                }
                DeleteObject(brush);
                ReleaseDC(window, context);
                GdiFlush();
            }
        }
        DefSubclassProc(window, message, wparam, lparam)
    }
}

/// Where the cursor is now, in a window's client pixels, or `None` when
/// Windows would not say. For a file drop: no pointer message arrives while
/// another program's drag is over the window. For a press after the pointer
/// came back without a move.
#[must_use]
pub fn cursor_position(window: isize) -> Option<(i32, i32)> {
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: `point` is a live local that Windows writes.
    let read = unsafe { GetCursorPos(&raw mut point) } != 0;
    read.then(|| to_client(window as HWND, point)).flatten()
}

/// What a window can take of a screen, which is all of it but the taskbar: its
/// left, top, right and bottom in the pixels of the desktop. `monitor` is the
/// handle of the screen. `None` when Windows would not say.
#[must_use]
pub fn work_area(monitor: isize) -> Option<(i32, i32, i32, i32)> {
    let mut screen = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: `screen` is a live local whose size Windows is told, and a
    // handle that is no longer valid only makes the call fail.
    let read = unsafe { GetMonitorInfoW(monitor as HMONITOR, &raw mut screen) } != 0;
    let area = screen.rcWork;
    read.then_some((area.left, area.top, area.right, area.bottom))
}

/// How much wider and taller a resizable window with the frame and the title
/// bar of the system is than what is in it, on a screen of `dpi` dots per inch.
#[must_use]
pub fn frame_size(dpi: u32) -> (u32, u32) {
    let mut frame = RECT::default();
    // SAFETY: `frame` is a live local; the call only computes.
    let known = unsafe {
        AdjustWindowRectExForDpi(
            &raw mut frame,
            WS_OVERLAPPEDWINDOW,
            0,
            WS_EX_WINDOWEDGE,
            dpi,
        )
    } != 0;
    if known {
        (
            frame.right.abs_diff(frame.left),
            frame.bottom.abs_diff(frame.top),
        )
    } else {
        (0, 0)
    }
}

/// Registers `app_id` for the current user with the name Windows shows beside
/// the notifications posted under it, unless a name is registered already, so
/// that an installer's stands. `false` when there is no such id to post under.
pub fn register_app_id(app_id: &str, name: &str) -> bool {
    // A backslash would make a key under a key, and nothing the registry's own.
    if app_id.is_empty() || app_id.contains(std::path::MAIN_SEPARATOR) {
        return false;
    }
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let key = wide(&format!(r"Software\Classes\AppUserModelId\{app_id}"));
    let value = wide("DisplayName");
    let name = wide(name);
    // SAFETY: `key` and `value` are NUL-terminated and outlive the calls, which
    // write nothing back, and the size given is that of `name` in bytes.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            null_mut(),
        ) == ERROR_SUCCESS
            || RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                REG_SZ,
                name.as_ptr().cast(),
                size_of_val(name.as_slice()) as u32,
            ) == ERROR_SUCCESS
    }
}

/// Which subclass this is, among whatever else has subclassed the window.
const ID: usize = 0x7275_6769;

/// Tells Windows where a window's own maximize button is, from now on.
/// `window` is a `HWND` as `raw-window-handle` reports it. `None` when the
/// window would not take the subclass.
pub fn attach(window: isize) -> Option<Caption> {
    let window = window as HWND;
    let shared = Arc::new(Shared::default());
    // The procedure holds a reference of its own, released by `Caption::drop`
    // when it removes the subclass. A window destroyed first makes that removal
    // fail, and the reference, a few bytes, is left.
    let reference = Arc::into_raw(Arc::clone(&shared)) as usize;
    // SAFETY: `window` is a live window of this thread, `caption` is a
    // `SUBCLASSPROC`, and `reference` is a pointer the procedure only reads
    // as `&Shared` and that stays alive until `RemoveWindowSubclass`.
    let attached = unsafe { SetWindowSubclass(window, Some(caption), ID, reference) } != 0;
    if !attached {
        // SAFETY: the pointer came from `Arc::into_raw` just above and
        // nothing else took it.
        drop(unsafe { Arc::from_raw(reference as *const Shared) });
        return None;
    }
    Some(Caption { window, shared })
}

impl Caption {
    /// Where the maximize button is, in client pixels, or `None` when the
    /// view has none. Set it after every layout.
    pub fn set_maximize(&self, button: Option<(i32, i32, i32, i32)>) {
        self.shared.set(1, button);
    }

    /// Where the minimize button is, as `set_maximize`.
    pub fn set_minimize(&self, button: Option<(i32, i32, i32, i32)>) {
        self.shared.set(0, button);
    }

    /// Where the close button is, as `set_maximize`.
    pub fn set_close(&self, button: Option<(i32, i32, i32, i32)>) {
        self.shared.set(2, button);
    }

    /// What the window procedure saw since the last call, in order.
    #[must_use]
    pub fn take_input(&self) -> Vec<CaptionInput> {
        self.shared
            .seen
            .lock()
            .map(|mut seen| std::mem::take(&mut *seen))
            .unwrap_or_default()
    }
}

impl Drop for Caption {
    fn drop(&mut self) {
        // SAFETY: the same window and id the subclass was attached with.
        let removed = unsafe { RemoveWindowSubclass(self.window, Some(caption), ID) } != 0;
        // A removal that fails (the window is gone, or this is not its
        // thread) leaves the reference, as `attach` says: the procedure may
        // still read it.
        if removed {
            // SAFETY: the procedure's reference, which it can no longer use.
            drop(unsafe { Arc::from_raw(Arc::as_ptr(&self.shared)) });
        }
    }
}

/// The window procedure. It answers where the caption buttons are and reports
/// what happens over them; everything else goes on to whoever came before.
///
/// # Safety
///
/// Called by Windows for the window this was attached to, with `reference`
/// as it was given to `SetWindowSubclass`.
unsafe extern "system" fn caption(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    reference: usize,
) -> LRESULT {
    // SAFETY: `reference` is the `Arc<Shared>` pointer from `attach`, which
    // outlives the subclass, and this only borrows it for the call.
    let shared = unsafe { &*(reference as *const Shared) };
    let forward = || {
        // SAFETY: forwarding the message this procedure was given.
        unsafe { DefSubclassProc(window, message, wparam, lparam) }
    };
    // Only over a button the application drew: the system's own caption
    // buttons, which report the same codes, stay with Windows.
    let own = || client_point(window, lparam).is_some_and(|(x, y)| shared.hit(x, y).is_some());
    match message {
        WM_NCHITTEST => {
            // The default answer first, so borders and everything else keep
            // working; only the button's own rectangle is overridden.
            let hit = forward();
            client_point(window, lparam)
                .and_then(|(x, y)| shared.hit(x, y))
                .map_or(hit, |button| button as LRESULT)
        }
        WM_NCMOUSEMOVE if is_button(wparam) => {
            if let Some((x, y)) = client_point(window, lparam) {
                shared.saw(CaptionInput::Hover(x, y));
            }
            // Forwarded, because this is the message Windows itself watches
            // to decide when to offer its window layouts.
            forward()
        }
        // Kept from Windows, which would otherwise start a move or track a
        // caption button the window does not have.
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if is_button(wparam) && own() => {
            if let Some((x, y)) = client_point(window, lparam) {
                shared.saw(CaptionInput::Down(x, y));
            }
            0
        }
        WM_NCLBUTTONUP if is_button(wparam) && own() => {
            if let Some((x, y)) = client_point(window, lparam) {
                shared.saw(CaptionInput::Up(x, y));
            }
            0
        }
        WM_NCMOUSELEAVE => {
            shared.saw(CaptionInput::Left);
            forward()
        }
        _ => forward(),
    }
}

/// The screen point a non-client message carries, in client pixels.
fn client_point(window: HWND, lparam: LPARAM) -> Option<(i32, i32)> {
    let point = POINT {
        x: i32::from((lparam & 0xffff) as i16),
        y: i32::from(((lparam >> 16) & 0xffff) as i16),
    };
    to_client(window, point)
}

/// A screen point in a window's client pixels.
fn to_client(window: HWND, mut point: POINT) -> Option<(i32, i32)> {
    // SAFETY: `point` is a live local, and a window handle that is no longer
    // valid only makes the call fail.
    (unsafe { ScreenToClient(window, &raw mut point) } != 0).then_some((point.x, point.y))
}

/// Whether a hit-test code a message carries is one of the caption buttons.
fn is_button(wparam: WPARAM) -> bool {
    HITS.iter().any(|&hit| wparam == hit as WPARAM)
}

#[cfg(test)]
mod caption_tests {
    use super::{HITS, HTCLOSE, HTMAXBUTTON, HTMINBUTTON, Shared, WPARAM, is_button};
    use windows_sys::Win32::UI::WindowsAndMessaging::{HTCAPTION, HTCLIENT};

    #[test]
    fn a_point_hits_the_button_it_is_inside_and_no_button_when_none_is_set() {
        let shared = Shared::default();
        assert_eq!(shared.hit(10, 10), None);
        shared.set(0, Some((0, 0, 40, 30)));
        shared.set(1, Some((40, 0, 80, 30)));
        shared.set(2, Some((80, 0, 120, 30)));
        assert_eq!(shared.hit(10, 10), Some(HTMINBUTTON));
        assert_eq!(shared.hit(50, 10), Some(HTMAXBUTTON));
        assert_eq!(shared.hit(100, 10), Some(HTCLOSE));
        assert_eq!(shared.hit(100, 40), None, "below the buttons");
        assert_eq!(shared.hit(-1, 10), None, "left of them");
        shared.set(1, None);
        assert_eq!(shared.hit(50, 10), None, "a button taken away is not hit");
        assert_eq!(shared.hit(10, 10), Some(HTMINBUTTON));
    }

    #[test]
    fn a_button_includes_its_left_and_top_edges_and_not_its_right_and_bottom() {
        let shared = Shared::default();
        shared.set(1, Some((40, 5, 80, 30)));
        assert_eq!(shared.hit(40, 5), Some(HTMAXBUTTON));
        assert_eq!(shared.hit(79, 29), Some(HTMAXBUTTON));
        assert_eq!(shared.hit(39, 10), None);
        assert_eq!(shared.hit(80, 10), None);
        assert_eq!(shared.hit(50, 4), None);
        assert_eq!(shared.hit(50, 30), None);
    }

    #[test]
    fn where_buttons_overlap_the_first_in_order_wins() {
        let shared = Shared::default();
        shared.set(2, Some((0, 0, 50, 50)));
        shared.set(1, Some((0, 0, 50, 50)));
        assert_eq!(shared.hit(10, 10), Some(HTMAXBUTTON));
    }

    #[test]
    fn only_the_three_caption_button_codes_are_buttons() {
        for hit in HITS {
            assert!(is_button(hit as WPARAM));
        }
        assert!(!is_button(HTCLIENT as WPARAM));
        assert!(!is_button(HTCAPTION as WPARAM));
    }
}

#[cfg(test)]
mod app_id_tests {
    use std::process::Command;

    #[test]
    fn an_app_id_is_registered_once_and_a_name_that_is_there_stands() {
        let id = format!("glassmere.test.{}", std::process::id());
        let key = format!(r"HKCU\Software\Classes\AppUserModelId\{id}");
        let reg = |args: &[&str]| {
            let output = Command::new("reg").args(args).output().unwrap();
            String::from_utf8_lossy(&output.stdout).into_owned()
        };
        let first = super::register_app_id(&id, "First name");
        let written = reg(&["query", &key, "/v", "DisplayName"]);
        let second = super::register_app_id(&id, "Second name");
        let kept = reg(&["query", &key, "/v", "DisplayName"]);
        reg(&["delete", &key, "/f"]);
        assert!(first && second);
        assert!(written.contains("First name"), "{written}");
        assert!(kept.contains("First name"), "{kept}");
        // Neither names a key of its own.
        assert!(!super::register_app_id("", "x"));
        let nested = ["a", "b"].join(std::path::MAIN_SEPARATOR_STR);
        assert!(!super::register_app_id(&nested, "x"));
    }
}

#[cfg(test)]
mod high_contrast_tests {
    use windows_sys::Win32::UI::Accessibility::{HCF_AVAILABLE, HCF_HIGHCONTRASTON};

    #[test]
    fn the_high_contrast_setting_can_be_read() {
        // Only read: nothing here changes the setting.
        assert!(super::high_contrast().is_some());
    }

    #[test]
    fn a_contrast_theme_is_on_only_when_its_flag_is_set() {
        assert!(super::contrast_is_on(HCF_HIGHCONTRASTON));
        // The other flags alone, or none, do not turn it on.
        assert!(!super::contrast_is_on(0));
        assert!(!super::contrast_is_on(HCF_AVAILABLE));
        // Windows sets several flags together.
        assert!(super::contrast_is_on(HCF_HIGHCONTRASTON | HCF_AVAILABLE));
    }

    #[test]
    fn a_window_colour_is_light_when_it_is_nearer_white() {
        // The window colours of High Contrast Black and White, Aquatic,
        // Dusk and Desert, as `COLORREF`s.
        assert!(!super::is_light(0x00_00_00_00));
        assert!(super::is_light(0x00_FF_FF_FF));
        assert!(!super::is_light(0x00_20_20_20));
        assert!(!super::is_light(0x00_2D_2D_2D));
        assert!(super::is_light(0x00_EF_FA_FF));
        // Blue is the darkest primary and green the lightest.
        assert!(!super::is_light(0x00_FF_00_00));
        assert!(super::is_light(0x00_00_FF_00));
    }
}

#[cfg(test)]
mod show_filled_tests {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Graphics::Gdi::{GetDC, GetPixel, ReleaseDC},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
            SetWindowPos, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        },
    };

    #[test]
    fn a_window_holds_the_colour_by_the_time_it_has_been_shown() {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: a system class, a live name, and no parent, menu or data.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                class.as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                16,
                16,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        assert!(!window.is_null());
        super::show_filled(window as isize, [10, 20, 30], || {
            let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
            // SAFETY: the window made above.
            unsafe { SetWindowPos(window, null_mut(), 0, 0, 0, 0, flags) };
        });
        // SAFETY: the window made above, and its context is released before it.
        let pixel = unsafe {
            let context = GetDC(window);
            let pixel = GetPixel(context, 8, 8);
            ReleaseDC(window, context);
            DestroyWindow(window);
            pixel
        };
        assert_eq!(pixel, 0x001E_140A);
    }
}
