//! What a `Context` exchanges with the host around a frame: watched files,
//! hot-reload state, the clipboard, window commands and the window frame,
//! file requests, notifications, the menu and the tray.

use super::*;

/// A file the host keeps current for `Ui::watched_bytes`.
#[cfg(feature = "std")]
pub(super) struct Watched {
    bytes: Arc<[u8]>,
    text: Option<Arc<str>>,
    error: Option<String>,
}

impl Context {
    /// Files the last declaration asked for through `Ui::watched_bytes`. Hosts
    /// load them, watch them for changes and report through `set_watched_file`.
    #[cfg(feature = "std")]
    pub fn watched_paths(&self) -> &[std::path::PathBuf] {
        &self.files.watch_requests
    }

    /// Whether the host has delivered this file (or an error for it) yet.
    #[cfg(feature = "std")]
    pub fn watched_known(&self, path: &std::path::Path) -> bool {
        self.files.watched.contains_key(path)
    }

    /// Delivers a file's content or a read error. An error keeps the last good
    /// content. Returns whether a declaration should follow.
    #[cfg(feature = "std")]
    pub fn set_watched_file(
        &mut self,
        path: &std::path::Path,
        content: core::result::Result<Vec<u8>, String>,
    ) -> bool {
        let old = self.files.watched.get(path);
        let changed = match content {
            Ok(bytes) => {
                if old.is_some_and(|old| *old.bytes == *bytes && old.error.is_none()) {
                    return false;
                }
                let text = core::str::from_utf8(&bytes).ok().map(Arc::from);
                self.files.watched.insert(
                    path.to_owned(),
                    Watched {
                        bytes: bytes.into(),
                        text,
                        error: None,
                    },
                );
                true
            }
            Err(error) => {
                let entry = self
                    .files
                    .watched
                    .entry(path.to_owned())
                    .or_insert(Watched {
                        bytes: Arc::from([]),
                        text: None,
                        error: None,
                    });
                let first = entry.error.as_deref() != Some(&error);
                entry.error = Some(error.clone());
                if first {
                    self.diagnose_resource(path, &error);
                }
                first
            }
        };
        if changed {
            self.pending |= Dirty::PAINT;
            self.redeclare.view_stale = true;
        }
        changed
    }

    /// Why the last load of a watched file failed, if it did.
    #[cfg(feature = "std")]
    pub fn watch_error(&self, path: &std::path::Path) -> Option<&str> {
        self.files.watched.get(path)?.error.as_deref()
    }

    #[cfg(feature = "std")]
    pub(crate) fn watched_bytes(&self, path: &std::path::Path) -> Option<Arc<[u8]>> {
        let watched = self.files.watched.get(path)?;
        // A file that never loaded has no content to show.
        (watched.error.is_none() || !watched.bytes.is_empty()).then(|| watched.bytes.clone())
    }

    #[cfg(feature = "std")]
    pub(crate) fn watched_text(&self, path: &std::path::Path) -> Option<Arc<str>> {
        self.files.watched.get(path)?.text.clone()
    }

    /// Asks for the app's state through `App::save_state` at the next
    /// batch; hosts call this before a development restart.
    pub fn request_hot_save(&mut self) {
        self.host.hot_save = true;
    }

    /// Answers a hot-save request with the state an `App` saves, and spends it.
    pub(crate) fn answer_hot_save(&mut self, state: impl FnOnce() -> Option<String>) {
        if self.host.hot_save {
            self.host.hot_save = false;
            self.host.hot_state = state();
        }
    }

    /// The state text the last declaration saved, once.
    pub fn take_hot_state(&mut self) -> Option<String> {
        self.host.hot_state.take()
    }

    /// What `Effects::copy` left, for the host to put on the clipboard.
    pub fn take_clip(&mut self) -> Option<crate::Clip> {
        self.host.clip_out.take()
    }

    /// Whether the application asked for what is on the clipboard. Answer with
    /// `set_clip`, which asks for a declaration of its own.
    pub fn take_paste_request(&mut self) -> bool {
        core::mem::take(&mut self.host.paste_requested)
    }

    /// What the host read from the clipboard.
    pub fn set_clip(&mut self, clip: crate::Clip) {
        self.host.clip_in = Some(clip);
        self.host.redraw_requested = true;
    }

    /// What the application asked the window to do: move it, resize it, minimize,
    /// maximize or close it. Hosts take these after a declaration.
    pub fn take_window_commands(&mut self) -> Vec<crate::WindowCommand> {
        core::mem::take(&mut self.window.window_commands)
    }

    /// What the host says about the window. Hosts set it before declaring;
    /// a view reads it through `Ui::window`.
    pub fn set_window_info(&mut self, info: crate::WindowInfo) {
        if self.window.window_info != info {
            self.window.window_info = info;
            self.pending |= Dirty::PAINT;
            self.redeclare.view_stale = true;
        }
    }

    pub(crate) fn window_info(&self) -> crate::WindowInfo {
        self.window.window_info
    }

    /// Whether a node is a title bar or inside one.
    pub(super) fn in_title_bar(&self, id: NodeId) -> bool {
        let mut at = Some(id);
        while let Some(id) = at {
            let Some(node) = self.nodes.get(&id) else {
                return false;
            };
            if node.control == Control::TitleBar {
                return true;
            }
            at = node.parent;
        }
        false
    }

    /// Where the maximize button of a title bar the view draws itself sits,
    /// in logical coordinates, for a host that tells the platform so that it
    /// can offer its own window layouts over it.
    pub fn maximize_button(&self) -> Option<Rect> {
        self.caption_button(1)
    }

    /// Where its minimize button sits, as `maximize_button`.
    pub fn minimize_button(&self) -> Option<Rect> {
        self.caption_button(0)
    }

    /// Where its close button sits, as `maximize_button`.
    pub fn close_button(&self) -> Option<Rect> {
        self.caption_button(2)
    }

    /// Where a caption button was last laid out.
    fn caption_button(&self, index: usize) -> Option<Rect> {
        self.nodes
            .get(&self.window.caption_buttons[index]?)
            .map(|node| node.bounds)
    }

    /// The logical size the window was last declared at.
    pub fn size(&self) -> Size {
        self.window.size
    }

    /// The edge a node resizes the window by, for a host choosing a cursor.
    pub fn resize_grip(&self, id: NodeId) -> Option<crate::ResizeEdge> {
        match self.nodes.get(&id)?.control {
            Control::ResizeGrip(edge) => Some(edge),
            _ => None,
        }
    }

    /// A file dialog a view asked for. Hosts put it up after the
    /// declaration and answer with `set_chosen_files`.
    #[cfg(feature = "std")]
    pub fn take_file_request(&mut self) -> Option<crate::FileRequest> {
        self.files.file_request.take()
    }

    /// What the dialog answered; an empty list means it was cancelled.
    #[cfg(feature = "std")]
    pub fn set_chosen_files(&mut self, paths: Vec<std::path::PathBuf>) {
        self.files.chosen_files = Some(paths);
        self.host.redraw_requested = true;
    }

    /// Files the operating system asked the application to open. Hosts set
    /// this before the first declaration and whenever more arrive.
    #[cfg(feature = "std")]
    pub fn set_opened_files(&mut self, paths: Vec<std::path::PathBuf>) {
        self.files.opened_files = paths;
        self.host.redraw_requested = true;
    }

    #[cfg(feature = "std")]
    pub(crate) fn opened_files(&self) -> &[std::path::PathBuf] {
        &self.files.opened_files
    }

    /// Notifications a view asked for, in the order it asked.
    pub fn take_notifications(&mut self) -> Vec<crate::Notification> {
        core::mem::take(&mut self.host.notifications)
    }

    /// The native menu a view last declared, taken once so that a host
    /// rebuilds it only when it changes.
    pub fn take_menu(&mut self) -> Option<crate::Menu> {
        self.host.menu_out.take()
    }

    /// Whether the view drew the menu it declared with `Ui::set_menu` itself
    /// in the last frame, in an app bar or with `Ui::menu_bar`. A host that
    /// has a menu bar of its own for the window leaves it out then, so the
    /// menu is not shown twice.
    pub fn menu_drawn(&self) -> bool {
        self.host.menu_drawn
    }

    /// Whether the view placed a title bar of its own in the last frame,
    /// with `Ui::app_bar` or `Ui::title_bar`. A host turns the system's
    /// title bar off for a window that did.
    pub fn wants_frameless(&self) -> bool {
        self.window.frameless
    }

    pub(crate) fn window_title(&self) -> &str {
        &self.window.window_title
    }

    /// The window's title, for an app bar that is not given one.
    pub fn set_window_title(&mut self, title: &str) {
        if self.window.window_title != title {
            title.clone_into(&mut self.window.window_title);
            self.redeclare.view_stale = true;
        }
    }

    /// The tray icon a view last declared, or `Some(None)` to take it away.
    pub fn take_tray(&mut self) -> Option<Option<crate::Tray>> {
        self.host.tray_out.take()
    }

    /// A press on a title bar of the application's own moves the window, and
    /// a second press near the first maximizes it instead; a press on an
    /// edge resizes. The platform takes the pointer over from there, so
    /// nothing more arrives until the drag is done.
    pub(super) fn press_window_frame(&mut self) {
        let Some(control) = self
            .pointer
            .captured
            .and_then(|id| self.nodes.get(&id))
            .map(|node| node.control.clone())
        else {
            return;
        };
        let at = self.pointer.position.unwrap_or_default();
        match control {
            Control::TitleBar => {
                let again = self.window.last_title_press.is_some_and(|(when, from)| {
                    self.now.saturating_sub(when) <= TITLE_DOUBLE_PRESS
                        && (from.x - at.x).hypot(from.y - at.y) <= TITLE_DOUBLE_PRESS_NEAR
                });
                self.window.last_title_press = (!again).then_some((self.now, at));
                self.window.window_commands.push(if again {
                    crate::WindowCommand::ToggleMaximize
                } else {
                    crate::WindowCommand::Drag
                });
                // The platform swallows the release, so nothing is held. What a
                // finger pressed goes on hearing it: that ends with the finger.
                self.pointer.captured = None;
                if !self.touch.touching {
                    self.pointer.pressed_on = None;
                }
            }
            Control::ResizeGrip(edge) => {
                self.window
                    .window_commands
                    .push(crate::WindowCommand::Resize(edge));
                self.pointer.captured = None;
            }
            _ => {}
        }
    }
}
