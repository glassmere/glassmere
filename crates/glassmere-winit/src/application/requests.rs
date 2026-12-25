//! What a declaration asks of the platform, carried out between frames:
//! window commands, notifications, the menu, the tray, file dialogs, and the
//! system's frame for a window that draws its own title bar.

use super::Application;
use crate::{conversions::direction, platform};
#[cfg(windows)]
use glassmere_core::Event;
#[cfg(windows)]
use glassmere_scene::Point;
use std::sync::mpsc::{Receiver, TryRecvError};
use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

impl Application {
    /// Fulfils what the last declaration asked the desktop for, and takes
    /// what a file dialog answered. Called between frames, because a file
    /// dialog may run a message loop of its own here and nothing may be
    /// borrowed across it.
    pub(crate) fn platform_requests(&mut self) {
        self.caption_frame();
        // A window that draws its own title bar asks for what the system's
        // one would have done. The platform takes the pointer over for a
        // move or a resize, so this happens between frames, where nothing of
        // this window's is borrowed.
        for command in self.context.take_window_commands() {
            let Some(state) = &self.state else {
                continue;
            };
            match command {
                glassmere_core::WindowCommand::Drag => {
                    if let Err(error) = state.window.drag_window() {
                        tracing::warn!("window drag not started: {error}");
                    }
                }
                glassmere_core::WindowCommand::Resize(edge) => {
                    if let Err(error) = state.window.drag_resize_window(direction(edge)) {
                        tracing::warn!("window resize drag not started: {error}");
                    }
                }
                glassmere_core::WindowCommand::Minimize => state.window.set_minimized(true),
                glassmere_core::WindowCommand::ToggleMaximize => {
                    state.window.set_maximized(!state.window.is_maximized());
                }
                glassmere_core::WindowCommand::Close => self.close_asked = true,
                other => debug_assert!(false, "unhandled window command {other:?}"),
            }
        }
        for notification in self.context.take_notifications() {
            let name = self.options.notification_name();
            platform::notify(notification, &self.options.resolved_app_id(), name);
        }
        // Only a menu the view declared differently comes out of the context,
        // so the platform's one is not rebuilt every frame.
        if let Some(menu) = self.context.take_menu() {
            self.declared_menu = Some(menu);
            // Dropping the old one first: two menus is one too many.
            self.menu = None;
            self.menu_attempted = false;
        }
        if self.context.wants_frameless() {
            self.turn_frame_off();
        }
        // The window's own menu bar is for a menu the view does not draw
        // itself, in an app bar or with `Ui::menu_bar`, and for a window that
        // has the system's frame: a Win32 menu bar sits under it.
        let native = cfg!(not(windows))
            || (self.options.decorations && !self.frameless && !self.context.menu_drawn());
        if !native {
            self.menu = None;
            self.menu_attempted = false;
        } else if !self.menu_attempted
            && let (Some(menu), Some(state)) = (&self.declared_menu, &self.state)
        {
            self.menu_attempted = true;
            self.menu = platform::NativeMenu::install(
                menu,
                &state.window,
                self.options.decorations && !self.frameless,
                self.context.theme(),
            );
        }
        if let Some(menu) = &mut self.menu {
            menu.set_theme(self.context.theme());
        }
        if let Some(tray) = self.context.take_tray() {
            match (&self.tray, &self.declared_tray, &tray) {
                (Some(native), Some(shown), Some(tray)) => {
                    native.update(shown, tray, &self.options.title);
                }
                _ => {
                    self.tray = None;
                    self.tray = tray
                        .as_ref()
                        .and_then(|tray| platform::NativeTray::install(tray, &self.options.title));
                }
            }
            self.declared_tray = tray;
        }
        if let Some(request) = self.context.take_file_request()
            && let Some(state) = &self.state
        {
            // The context hands out the next request only after the answer.
            let window = state.window.clone();
            self.file_dialog = Some(platform::choose_files(&window, request, self.wake.clone()));
        }
        self.poll_file_dialog();
    }

    /// Whether a file dialog of this window is open, which Windows then gives
    /// no input to. Elsewhere it is waited for, so nobody finds it open.
    pub(crate) fn choosing_files(&self) -> bool {
        self.file_dialog.is_some()
    }

    /// Hands over what the file dialog answered, once it has.
    fn poll_file_dialog(&mut self) {
        let paths = match self.file_dialog.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(paths)) => paths,
            // It was not shown, which is answered as if it was cancelled.
            Some(Err(TryRecvError::Disconnected)) => Vec::new(),
        };
        self.file_dialog = None;
        self.context.set_chosen_files(paths);
        self.request_redraw();
    }

    /// A command was chosen in a native menu. A check item there flips its
    /// own mark when it is chosen, whatever the application then decides, so
    /// a menu that holds it as a check item is installed again, and a tray
    /// menu built again, from what the view declares: the mark always shows
    /// the application's state.
    pub(crate) fn native_command_chosen(&mut self, id: &str) {
        if self
            .declared_menu
            .as_ref()
            .is_some_and(|menu| platform::is_check_item(&menu.entries, id))
        {
            self.menu = None;
            self.menu_attempted = false;
        }
        if let Some(tray) = &self.declared_tray
            && let Some(native) = &self.tray
            && platform::is_check_item(&tray.menu.entries, id)
        {
            native.set_menu(tray);
        }
    }

    /// Turns the system's frame off, for a view that placed a title bar of
    /// its own.
    fn turn_frame_off(&mut self) {
        let Some(state) = &mut self.state else {
            return;
        };
        if self.frameless || !self.options.decorations {
            return;
        }
        self.frameless = true;
        // Without the frame the window would keep its outer size and so gain
        // the room the frame took; it keeps the client area instead. A Wayland
        // compositor only answers later, with that outer size, so the size is
        // asked for once more then.
        let (size, at) = (state.window.inner_size(), state.window.inner_position());
        state.window.set_decorations(false);
        // The shadow and rounded corners the frame gave it stay.
        #[cfg(target_os = "windows")]
        {
            use winit::platform::windows::{CornerPreference, WindowExtWindows};
            frame_shadow(&state.window);
            state.window.set_corner_preference(CornerPreference::Round);
        }
        if !state.window.is_maximized() {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a resize that is not applied at once arrives as a `Resized` event"
            )]
            let _ = state.window.request_inner_size(size);
            let wayland = state
                .window
                .window_handle()
                .is_ok_and(|handle| matches!(handle.as_raw(), RawWindowHandle::Wayland(_)));
            self.frame_kept = wayland.then(|| size.to_logical(state.window.scale_factor()));
            if let Ok(at) = at {
                state.window.set_outer_position(at);
            }
            state.resize();
        }
    }

    /// Shows a window, which was created hidden: it draws the frame its view
    /// declares, takes what that asked of the platform, draws again, and only
    /// then appears. A view may place a title bar of its own, and the system's
    /// must not be seen first.
    pub(crate) fn show_settled(&mut self, event_loop: &ActiveEventLoop) {
        for _ in 0..2 {
            if let Err(error) = self.redraw(event_loop) {
                self.fail(error);
                return;
            }
            self.platform_requests();
        }
        if let Some(state) = &self.state {
            self.show(state);
            state.window.request_redraw();
        }
    }

    /// Makes the window appear. Windows loses what the CPU renderer draws to a
    /// hidden window, which would appear blank, white or black, so it appears
    /// in its background colour until the next frame.
    fn show(&self, state: &crate::window::WindowState) {
        #[cfg(windows)]
        if matches!(state.surfaces, crate::window::Surfaces::Cpu { .. })
            && let Ok(handle) = state.window.window_handle()
            && let RawWindowHandle::Win32(handle) = handle.as_raw()
        {
            let glassmere_scene::Color(red, green, blue, _) =
                super::redraw::clear_colour(&self.options, &self.context);
            glassmere_win32::show_filled(isize::from(handle.hwnd), [red, green, blue], || {
                state.window.set_visible(true);
            });
            return;
        }
        state.window.set_visible(true);
    }

    /// Tells Windows where the application's own maximize button is, and
    /// turns what its window procedure saw over it into ordinary events: the
    /// button belongs to the caption as far as Windows is concerned, so no
    /// mouse message of its own reaches it. On every other platform this
    /// does nothing.
    #[cfg(windows)]
    fn caption_frame(&mut self) {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Some(state) = &self.state else {
            return;
        };
        let scale = state.scale() as f32;
        if self.caption.is_none() {
            let handle = state.window.window_handle().map(|handle| handle.as_raw());
            let Ok(RawWindowHandle::Win32(handle)) = handle else {
                return;
            };
            self.caption = glassmere_win32::attach(isize::from(handle.hwnd));
        }
        let Some(caption) = &self.caption else {
            return;
        };
        let pixels = |button: Option<glassmere_scene::Rect>| {
            button.map(|button| {
                (
                    (button.x * scale) as i32,
                    (button.y * scale) as i32,
                    ((button.x + button.width) * scale) as i32,
                    ((button.y + button.height) * scale) as i32,
                )
            })
        };
        caption.set_minimize(pixels(self.context.minimize_button()));
        caption.set_maximize(pixels(self.context.maximize_button()));
        caption.set_close(pixels(self.context.close_button()));
        let seen = caption.take_input();
        for event in seen {
            if !caption_reaches(event, self.blocked) {
                continue;
            }
            match event {
                glassmere_win32::CaptionInput::Hover(x, y) => self.caption_pointer(x, y, scale),
                // Read here, after the client's own messages: a pointer that
                // went from the title bar into the client is already there.
                glassmere_win32::CaptionInput::Left if self.pointer_inside => {}
                glassmere_win32::CaptionInput::Left => self.input(Event::PointerLeft),
                glassmere_win32::CaptionInput::Down(x, y) => {
                    self.caption_pointer(x, y, scale);
                    self.input(Event::pointer_down());
                }
                glassmere_win32::CaptionInput::Up(x, y) => {
                    self.caption_pointer(x, y, scale);
                    self.input(Event::pointer_up());
                }
                _ => {}
            }
            self.request_redraw();
        }
    }

    /// The pointer over the maximize button, which Windows reports in client
    /// pixels outside the usual mouse messages.
    #[cfg(windows)]
    fn caption_pointer(&mut self, x: i32, y: i32, scale: f32) {
        self.pointer = Point {
            x: x as f32 / scale,
            y: y as f32 / scale,
        };
        self.input(Event::pointer_moved(self.pointer));
    }

    #[cfg(not(windows))]
    fn caption_frame(&mut self) {}
}

/// Draws the system's shadow around a window without the system's frame.
#[cfg(windows)]
pub(crate) fn frame_shadow(window: &winit::window::Window) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|handle| handle.as_raw())
    {
        glassmere_win32::frame_shadow(isize::from(handle.hwnd));
    }
}

/// Whether what Windows saw over a caption button is for the window.
#[cfg(windows)]
fn caption_reaches(event: glassmere_win32::CaptionInput, blocked: bool) -> bool {
    // Leaving is let through: it only takes a hover away.
    !blocked || event == glassmere_win32::CaptionInput::Left
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use glassmere_win32::CaptionInput;

    #[test]
    fn a_blocked_window_hears_no_caption_presses() {
        for input in [
            CaptionInput::Hover(1, 1),
            CaptionInput::Down(1, 1),
            CaptionInput::Up(1, 1),
        ] {
            assert!(caption_reaches(input, false));
            assert!(!caption_reaches(input, true), "{input:?}");
        }
        // Leaving only takes the hover away.
        assert!(caption_reaches(CaptionInput::Left, true));
    }
}
