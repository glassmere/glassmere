//! The desktop's own dialogs, notifications, menus and tray icon.
//!
//! The framework asks (`Context::take_file_request`, `take_notifications`,
//! `take_menu`, `take_tray`) and this answers with the platform's versions.
//! Everything here is behind the `platform` feature, because each one is a
//! dependency an application may not want in its binary. Without the
//! feature the requests are not fulfilled and nothing else changes.

#[cfg(not(feature = "platform"))]
pub(crate) use disabled::*;
#[cfg(feature = "platform")]
pub(crate) use enabled::*;

#[cfg(feature = "platform")]
mod enabled {
    use crate::wakeup::WakeHandle;
    use glassmere_core::{
        Command, FileKind, FileRequest, Menu, MenuEntry, Notification, Theme, Tray,
    };
    use glassmere_scene::Image;
    use std::{
        path::{Path, PathBuf},
        sync::{
            OnceLock,
            mpsc::{self, TrySendError},
        },
        thread,
    };
    use winit::window::Window;

    /// Puts up a file dialog. The paths chosen come through the channel, an
    /// empty list when it was cancelled; one that closes without them could
    /// not show the dialog.
    ///
    /// On Windows the dialog runs on a thread of its own, which wakes the loop
    /// when it is done. Here, inside winit's event handler, winit would put off
    /// a repaint of the window by asking for another one, over and over. The
    /// messages of a timer come after those of a repaint, so the dialog, which
    /// fills its list by timers, would stay empty and a core would be busy.
    ///
    /// Elsewhere it is waited for, and the answer is there on return. Call it
    /// between frames: the dialog runs a message loop of its own, so anything
    /// borrowed across it would still be borrowed when a window repaints
    /// inside it.
    pub(crate) fn choose_files(
        window: &Window,
        request: FileRequest,
        wake: WakeHandle,
    ) -> mpsc::Receiver<Vec<PathBuf>> {
        let mut dialog = rfd::FileDialog::new()
            .set_title(&request.title)
            .set_parent(window);
        for (name, extensions) in &request.filters {
            let extensions: Vec<&str> = extensions.iter().map(String::as_str).collect();
            dialog = dialog.add_filter(name, &extensions);
        }
        if let Some(directory) = &request.directory {
            dialog = dialog.set_directory(starting_directory(directory));
        }
        if let Some(name) = &request.file_name {
            dialog = dialog.set_file_name(name);
        }
        let (send, chosen) = mpsc::channel();
        let show = move || {
            // The window may be gone when the dialog closes.
            send.send(show_dialog(dialog, request.kind)).ok();
            wake.wake();
        };
        #[cfg(windows)]
        if let Err(error) = thread::Builder::new()
            .name("glassmere-file-dialog".to_owned())
            .spawn(show)
        {
            tracing::error!("the file dialog's thread not started: {error}");
        }
        #[cfg(not(windows))]
        show();
        chosen
    }

    /// Shows the dialog and waits until it closes.
    fn show_dialog(dialog: rfd::FileDialog, kind: FileKind) -> Vec<PathBuf> {
        match kind {
            FileKind::Open => dialog.pick_file().into_iter().collect(),
            FileKind::OpenMany => dialog.pick_files().unwrap_or_default(),
            FileKind::Save => dialog.save_file().into_iter().collect(),
            FileKind::Directory => dialog.pick_folder().into_iter().collect(),
            other => {
                debug_assert!(false, "unhandled file dialog {other:?}");
                Vec::new()
            }
        }
    }

    /// Where the dialog opens. The Windows one ignores a folder that is
    /// relative or written with forward slashes, and the Linux portal needs
    /// an absolute one.
    fn starting_directory(directory: &Path) -> PathBuf {
        std::path::absolute(directory).unwrap_or_else(|_| directory.to_path_buf())
    }

    /// Hands a notification to the thread that posts them, which returns at
    /// once: a notification server that is slow to start, or never answers,
    /// holds up that thread and not the event loop. They are posted in the
    /// order they were asked for, under the application's id, so the server
    /// can find its `.desktop` file; notify-rust would use the executable's
    /// name. `name` is there when the application chose the id itself.
    pub(crate) fn notify(notification: Notification, app_id: &str, name: Option<&str>) {
        static POSTER: OnceLock<Poster> = OnceLock::new();
        POSTER.get_or_init(|| Poster::start(show)).post(Post {
            notification,
            app_id: app_id.to_owned(),
            name: name.map(str::to_owned),
        });
    }

    /// A notification and what it is posted under.
    struct Post {
        notification: Notification,
        app_id: String,
        name: Option<String>,
    }

    /// How many notifications may wait for the desktop to take the one before
    /// them. Later ones are dropped, so a view that posts in a loop cannot
    /// queue without end behind a desktop that never answers.
    const WAITING: usize = 8;

    /// One thread that shows what it is handed, one after the other.
    struct Poster(mpsc::SyncSender<Post>);

    impl Poster {
        fn start(mut show: impl FnMut(Post) + Send + 'static) -> Self {
            let (queue, waiting) = mpsc::sync_channel(WAITING);
            // Without the thread the receiver is gone and `post` says so.
            if let Err(error) = thread::Builder::new()
                .name("glassmere-notify".into())
                .spawn(move || waiting.into_iter().for_each(&mut show))
            {
                crate::report(format_args!("notification thread not started: {error}"));
            }
            Self(queue)
        }

        fn post(&self, post: Post) {
            match self.0.try_send(post) {
                Ok(()) => {}
                Err(TrySendError::Full(_)) => crate::report(format_args!(
                    "notification dropped: {WAITING} are waiting for the desktop already"
                )),
                Err(TrySendError::Disconnected(_)) => {
                    crate::report(format_args!("notification not shown: its thread is gone"));
                }
            }
        }
    }

    fn show(post: Post) {
        let Post {
            notification,
            app_id,
            name,
        } = post;
        let mut post = notify_rust::Notification::new();
        post.appname(&app_id)
            .summary(&notification.title)
            .body(&notification.body);
        // Windows labels a notification with the name registered for the id
        // it is posted under, and without one posts it as PowerShell's.
        #[cfg(windows)]
        if let Some(name) = &name
            && glassmere_win32::register_app_id(&app_id, name)
        {
            post.app_id(&app_id);
        }
        #[cfg(not(windows))]
        let _ = name;
        // macOS notifications have no urgency.
        #[cfg(not(target_os = "macos"))]
        if notification.urgent {
            post.urgency(notify_rust::Urgency::Critical);
        }
        if let Err(error) = post.show() {
            // Reported where a developer sees it even with no subscriber: the
            // thread shows these long after the call that asked for them.
            crate::report(format_args!("notification not shown: {error}"));
        }
    }

    /// The application's menu where the platform has one of its own. That is
    /// the menu bar on macOS and, for a window with the system's frame whose
    /// view does not draw the menu itself, the window's own menu bar on
    /// Windows. A window that draws its own title bar has no room for a
    /// Win32 menu bar, and on Linux a menu bar belongs to the window as well
    /// and is not put there, so `Ui::menu_bar` or an `AppBar` draws it
    /// instead.
    ///
    /// The Windows bar is attached to the window and detached when this is
    /// dropped. Windows opens it on Alt or F10, as it does for any window
    /// with a menu bar. The framework does not use a lone Alt or F10, but a
    /// shortcut with Alt in it is offered to the bar's mnemonics by Windows
    /// as well; none of this has been tried on a real desktop.
    pub(crate) struct NativeMenu(
        #[allow(dead_code, reason = "kept so that dropping it removes the menu")] Held,
    );

    #[cfg(windows)]
    type Held = glassmere_win32::MenuBar;
    #[cfg(not(windows))]
    type Held = muda::Menu;

    impl NativeMenu {
        /// `framed` is whether the window has the system's frame, and
        /// `theme` the one the window follows, for a bar that is drawn dark
        /// or light with it.
        pub(crate) fn install(
            menu: &Menu,
            window: &Window,
            framed: bool,
            theme: &Theme,
        ) -> Option<Self> {
            #[cfg(not(windows))]
            let _ = (window, framed, theme);
            let native = build(&menu.entries)?;
            #[cfg(target_os = "macos")]
            native.init_for_nsapp();
            #[cfg(windows)]
            return framed
                .then(|| attach(window, native, theme))
                .flatten()
                .map(Self);
            #[cfg(not(windows))]
            Some(Self(native))
        }

        /// The bar follows the window's theme.
        pub(crate) fn set_theme(&mut self, theme: &Theme) {
            #[cfg(windows)]
            self.0.set_dark(theme.is_dark());
            #[cfg(not(windows))]
            let _ = theme;
        }
    }

    #[cfg(windows)]
    fn attach(window: &Window, menu: muda::Menu, theme: &Theme) -> Option<Held> {
        let bar =
            hwnd(window).and_then(|hwnd| glassmere_win32::attach_menu(hwnd, menu, theme.is_dark()));
        if bar.is_none() {
            tracing::warn!("menu bar not attached to the window");
        }
        bar
    }

    /// The window as Windows knows it.
    #[cfg(windows)]
    fn hwnd(window: &Window) -> Option<isize> {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(isize::from(handle.hwnd)),
            _ => None,
        }
    }

    /// An icon in the notification area, with the menu it opens. Dropping it
    /// takes the icon away.
    pub(crate) struct NativeTray(
        #[allow(dead_code, reason = "kept so that dropping it removes the icon")]
        tray_icon::TrayIcon,
    );

    impl NativeTray {
        pub(crate) fn install(tray: &Tray, app_title: &str) -> Option<Self> {
            // Nothing here reads the icon's mouse events, and without a
            // handler tray-icon keeps every one in a queue with no bound.
            tray_icon::TrayIconEvent::set_event_handler(Some(|_| {}));
            let mut builder = tray_icon::TrayIconBuilder::new()
                .with_title(tray_title(app_title, tray))
                .with_tooltip(&tray.tooltip);
            if let Some(menu) = tray_menu(tray) {
                builder = builder.with_menu(menu);
            }
            if let Some(icon) = tray_icon(tray) {
                builder = builder.with_icon(icon);
            }
            builder
                .build()
                .inspect_err(|error| tracing::warn!("tray icon not shown: {error}"))
                .ok()
                .map(Self)
        }

        /// Changes the icon from showing `shown` to showing `tray` in place:
        /// the platform keeps the one icon (on Linux the same
        /// `StatusNotifierItem`), so it does not blink or close its open menu
        /// for a part that did not change.
        pub(crate) fn update(&self, shown: &Tray, tray: &Tray, app_title: &str) {
            fn pixels(tray: &Tray) -> Option<(u32, u32, &[u8])> {
                tray.icon.as_ref().and_then(Image::pixels)
            }
            if tray_title(app_title, tray) != tray_title(app_title, shown) {
                self.0.set_title(Some(tray_title(app_title, tray)));
            }
            if tray.tooltip != shown.tooltip
                && let Err(error) = self.0.set_tooltip(Some(&tray.tooltip))
            {
                tracing::warn!("tray tooltip not changed: {error}");
            }
            if pixels(tray) != pixels(shown)
                && let Err(error) = self.0.set_icon(tray_icon(tray))
            {
                tracing::warn!("tray icon not changed: {error}");
            }
            if tray.menu != shown.menu {
                self.set_menu(tray);
            }
        }

        /// Builds the icon's menu again from what `tray` declares.
        pub(crate) fn set_menu(&self, tray: &Tray) {
            self.0.set_menu(tray_menu(tray));
        }
    }

    /// The icon's title, which Linux shows where it lists the icons (the
    /// `StatusNotifierItem` `Title`): the application's, or the tooltip of an
    /// untitled one.
    fn tray_title<'a>(app_title: &'a str, tray: &'a Tray) -> &'a str {
        if app_title.is_empty() {
            &tray.tooltip
        } else {
            app_title
        }
    }

    fn tray_menu(tray: &Tray) -> Option<Box<dyn tray_icon::menu::ContextMenu>> {
        if tray.menu.is_empty() {
            return None;
        }
        build(&tray.menu.entries)
            .map(|menu| Box::new(menu) as Box<dyn tray_icon::menu::ContextMenu>)
    }

    fn tray_icon(tray: &Tray) -> Option<tray_icon::Icon> {
        let (width, height, pixels) = tray.icon.as_ref().and_then(Image::pixels)?;
        tray_icon::Icon::from_rgba(crate::input::straight_rgba(pixels), width, height).ok()
    }

    /// Builds a platform menu. Each command keeps its own id, so the event
    /// that comes back names the command the view declared.
    fn build(entries: &[MenuEntry]) -> Option<muda::Menu> {
        let items = items(entries);
        let borrowed: Vec<&dyn muda::IsMenuItem> = items.iter().map(AsRef::as_ref).collect();
        muda::Menu::with_items(&borrowed)
            .inspect_err(|error| tracing::warn!("menu not built: {error}"))
            .ok()
    }

    /// Whether anything in these entries can be chosen: a submenu with
    /// nothing to choose is greyed, as the drawn menu greys it.
    pub(super) fn any_enabled(entries: &[MenuEntry]) -> bool {
        entries.iter().any(|entry| match entry {
            MenuEntry::Command(command) => command.enabled,
            MenuEntry::Submenu { entries, .. } => any_enabled(entries),
            _ => false,
        })
    }

    fn items(entries: &[MenuEntry]) -> Vec<Box<dyn muda::IsMenuItem>> {
        entries
            .iter()
            .filter_map(|entry| -> Option<Box<dyn muda::IsMenuItem>> {
                Some(match entry {
                    // A toggle is a check item, and an icon goes on the item
                    // when it has pixels: a vector icon has none to give.
                    MenuEntry::Command(command) => match (command.checked, native_icon(command)) {
                        (Some(checked), _) => Box::new(muda::CheckMenuItem::with_id(
                            command.id.clone(),
                            label(command),
                            command.enabled,
                            checked,
                            None,
                        )),
                        (None, Some(icon)) => Box::new(muda::IconMenuItem::with_id(
                            command.id.clone(),
                            label(command),
                            command.enabled,
                            Some(icon),
                            None,
                        )),
                        (None, None) => Box::new(muda::MenuItem::with_id(
                            command.id.clone(),
                            label(command),
                            command.enabled,
                            None,
                        )),
                    },
                    MenuEntry::Separator => Box::new(muda::PredefinedMenuItem::separator()),
                    MenuEntry::Submenu { label, entries } => {
                        let inside = items(entries);
                        let borrowed: Vec<&dyn muda::IsMenuItem> =
                            inside.iter().map(AsRef::as_ref).collect();
                        let enabled = any_enabled(entries);
                        let label = literal(label);
                        Box::new(muda::Submenu::with_items(label, enabled, &borrowed).ok()?)
                    }
                    other => {
                        debug_assert!(false, "unhandled menu entry {other:?}");
                        return None;
                    }
                })
            })
            .collect()
    }

    /// A command's icon as a native menu takes it: straight-alpha pixels.
    /// Only an icon in its own colours goes there: the host does not know
    /// the colour of a native menu's text to tint one with.
    fn native_icon(command: &Command) -> Option<muda::Icon> {
        let icon = command
            .icon
            .as_ref()
            .filter(|icon| icon.tint_mode() == glassmere_core::ImageTint::None)?;
        let (width, height, pixels) = icon.image().pixels()?;
        muda::Icon::from_rgba(crate::input::straight_rgba(pixels), width, height)
            .inspect_err(|error| tracing::warn!("menu icon not used: {error}"))
            .ok()
    }

    /// The shortcut goes in the label, because the framework dispatches its
    /// own shortcuts and a platform accelerator would fire them twice. The
    /// tab puts it in the accelerator column on Windows and macOS. A Linux
    /// tray menu travels over D-Bus, where a tab is shown as it is and there
    /// is no column for it, so the shortcut is left out there: it does not
    /// work from a tray menu anyway.
    fn label(command: &Command) -> String {
        literal(&match &command.shortcut {
            Some(shortcut) if !cfg!(unix) || cfg!(target_os = "macos") => {
                format!("{}\t{}", command.label, shortcut.describe())
            }
            _ => command.label.clone(),
        })
    }

    /// muda reads a lone `&` as the mark of a mnemonic, and `&&` as the
    /// character, which the drawn menu shows.
    fn literal(text: &str) -> String {
        text.replace('&', "&&")
    }

    /// Commands chosen in a platform menu and not yet taken.
    static CHOSEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    /// Has a choice in a platform menu wake the event loop. On Linux the tray
    /// menu is served over D-Bus from a thread of its own, so nothing else
    /// would wake the loop and a chosen command would wait for unrelated
    /// input. Once a handler is set, muda's own channel stays empty.
    pub(crate) fn wake_on_menu_events(wake: WakeHandle) {
        muda::MenuEvent::set_event_handler(Some(std::sync::Arc::new(
            move |event: muda::MenuEvent| {
                if let Ok(mut chosen) = CHOSEN.lock() {
                    chosen.push(event.id.0);
                }
                wake.wake();
            },
        )));
    }

    /// Commands chosen in a platform menu since the last call.
    pub(crate) fn chosen_commands() -> Vec<String> {
        CHOSEN
            .lock()
            .map(|mut chosen| std::mem::take(&mut *chosen))
            .unwrap_or_default()
    }

    #[cfg(test)]
    mod tests {
        use super::{Post, Poster, WAITING, tray_title};
        use glassmere_core::{Notification, Tray};
        use std::{
            sync::mpsc::{self, RecvTimeoutError},
            time::Duration,
        };

        const PATIENCE: Duration = Duration::from_secs(10);

        /// The native submenus `items` builds, by label with whether each is
        /// enabled. macOS builds its menus on the main thread only.
        #[cfg(not(target_os = "macos"))]
        #[test]
        fn a_native_submenu_is_disabled_while_nothing_in_it_can_be_chosen() {
            use super::items;
            use glassmere_core::{Command, MenuEntry};
            let command = |id: &str, enabled: bool| {
                MenuEntry::Command(Command::with_id(id, id, None).enabled(enabled))
            };
            let entries = [
                MenuEntry::submenu("Nothing", [command("save", false)]),
                MenuEntry::submenu("Something", [command("save", false), command("copy", true)]),
            ];
            let built: Vec<_> = items(&entries)
                .iter()
                .map(|item| match item.kind() {
                    muda::MenuItemKind::Submenu(submenu) => (submenu.text(), submenu.is_enabled()),
                    _ => panic!("a submenu is built as one"),
                })
                .collect();
            assert_eq!(
                built,
                [
                    ("Nothing".to_owned(), false),
                    ("Something".to_owned(), true)
                ]
            );
        }

        #[cfg(not(target_os = "macos"))]
        #[test]
        fn an_ampersand_in_a_label_is_shown_and_not_read_as_a_mnemonic() {
            use super::items;
            use glassmere_core::{Command, MenuEntry};
            let find = || Command::with_id("find", "Find & Replace", None);
            let entries = [
                MenuEntry::Command(find()),
                MenuEntry::Command(find().checked(true)),
                MenuEntry::submenu("Cut & Paste", [MenuEntry::Command(find())]),
            ];
            let built: Vec<String> = items(&entries)
                .iter()
                .map(|item| match item.kind() {
                    muda::MenuItemKind::MenuItem(item) => item.text(),
                    muda::MenuItemKind::Check(item) => item.text(),
                    muda::MenuItemKind::Submenu(item) => item.text(),
                    _ => panic!("unexpected kind"),
                })
                .collect();
            assert_eq!(
                built,
                ["Find && Replace", "Find && Replace", "Cut && Paste"]
            );
        }

        /// The Windows dialog ignores a folder written any other way.
        #[cfg(windows)]
        #[test]
        fn a_dialog_folder_is_handed_over_absolute_and_with_backslashes() {
            use super::starting_directory;
            use std::path::Path;
            let written = |folder: &str| {
                let folder = starting_directory(Path::new(folder));
                folder.to_string_lossy().into_owned()
            };
            assert_eq!(written("C:/Users/Public"), r"C:\Users\Public");
            assert_eq!(written(r"C:\Users\Public\..\Public"), r"C:\Users\Public");
            let here = std::env::current_dir().unwrap().join("src");
            assert_eq!(written("src"), here.to_string_lossy());
        }

        #[test]
        fn a_tray_is_titled_after_the_app() {
            let tray = Tray::new("2 files waiting");
            assert_eq!(tray_title("Mailer", &tray), "Mailer");
        }

        #[test]
        fn a_tray_of_an_untitled_app_is_titled_after_its_tooltip() {
            let tray = Tray::new("2 files waiting");
            assert_eq!(tray_title("", &tray), "2 files waiting");
        }

        fn post(title: &str) -> Post {
            Post {
                notification: Notification::new(title, ""),
                app_id: "app".into(),
                name: None,
            }
        }

        #[test]
        fn a_desktop_slow_to_answer_does_not_hold_up_the_caller() {
            let (release_tx, release_rx) = mpsc::channel::<()>();
            let (shown_tx, shown_rx) = mpsc::channel();
            let poster = Poster::start(move |post| {
                // A desktop that answers only once the caller is back, so a
                // busy machine cannot be mistaken for a caller that waited.
                let returned = release_rx.recv_timeout(PATIENCE) != Err(RecvTimeoutError::Timeout);
                shown_tx.send((post.notification.title, returned)).ok();
            });
            poster.post(post("first"));
            poster.post(post("second"));
            drop(release_tx);
            let shown: Vec<_> = (0..2)
                .map(|_| shown_rx.recv_timeout(PATIENCE * 2).unwrap())
                .collect();
            let expected = [("first".to_owned(), true), ("second".to_owned(), true)];
            assert_eq!(shown, expected, "in the order asked for, without waiting");
        }

        #[test]
        fn notifications_past_the_waiting_limit_are_dropped_and_the_rest_keep_their_order() {
            let (started_tx, started_rx) = mpsc::channel();
            let (release_tx, release_rx) = mpsc::channel::<()>();
            let (shown_tx, shown_rx) = mpsc::channel();
            let poster = Poster::start(move |post| {
                started_tx.send(()).ok();
                // A desktop that does not answer until the test lets go.
                release_rx.recv().ok();
                shown_tx.send(post.notification.title).ok();
            });
            poster.post(post("0"));
            started_rx.recv_timeout(PATIENCE).unwrap();
            for number in 1..=WAITING + 4 {
                poster.post(post(&number.to_string()));
            }
            drop(release_tx);
            drop(poster);
            // The channel closes when the thread has shown what it was given.
            let shown: Vec<String> = shown_rx.iter().collect();
            let expected: Vec<String> = (0..=WAITING).map(|number| number.to_string()).collect();
            assert_eq!(shown, expected);
        }
    }
}

#[cfg(not(feature = "platform"))]
mod disabled {
    use glassmere_core::{FileRequest, Menu, Notification, Theme, Tray};
    use std::{path::PathBuf, sync::mpsc};
    use winit::window::Window;

    pub(crate) fn choose_files(
        _: &Window,
        _: FileRequest,
        _: crate::wakeup::WakeHandle,
    ) -> mpsc::Receiver<Vec<PathBuf>> {
        tracing::warn!("a file dialog was asked for without the `platform` feature");
        mpsc::channel().1
    }

    pub(crate) fn notify(_: Notification, _: &str, _: Option<&str>) {
        tracing::warn!("a notification was asked for without the `platform` feature");
    }

    pub(crate) struct NativeMenu;

    impl NativeMenu {
        pub(crate) fn install(_: &Menu, _: &Window, _: bool, _: &Theme) -> Option<Self> {
            None
        }

        pub(crate) fn set_theme(&mut self, _: &Theme) {}
    }

    pub(crate) struct NativeTray;

    impl NativeTray {
        pub(crate) fn install(_: &Tray, _: &str) -> Option<Self> {
            None
        }

        pub(crate) fn update(&self, _: &Tray, _: &Tray, _: &str) {}

        pub(crate) fn set_menu(&self, _: &Tray) {}
    }

    pub(crate) fn wake_on_menu_events(_: crate::wakeup::WakeHandle) {}

    pub(crate) fn chosen_commands() -> Vec<String> {
        Vec::new()
    }
}

/// Whether the command `id` is a check item somewhere in these entries.
pub(crate) fn is_check_item(entries: &[glassmere_core::MenuEntry], id: &str) -> bool {
    entries.iter().any(|entry| match entry {
        glassmere_core::MenuEntry::Command(command) => {
            command.id == id && command.checked.is_some()
        }
        glassmere_core::MenuEntry::Submenu { entries, .. } => is_check_item(entries, id),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::is_check_item;
    use glassmere_core::{Command, MenuEntry};

    #[test]
    fn a_check_item_is_found_in_a_submenu_and_an_ordinary_command_is_not_one() {
        let entries = [
            MenuEntry::Command(Command::with_id("open", "Open", None)),
            MenuEntry::submenu(
                "View",
                [MenuEntry::Command(
                    Command::with_id("wrap", "Word wrap", None).checked(false),
                )],
            ),
        ];
        assert!(is_check_item(&entries, "wrap"));
        assert!(!is_check_item(&entries, "open"));
        assert!(!is_check_item(&entries, "missing"));
    }

    #[cfg(feature = "platform")]
    #[test]
    fn a_submenu_with_nothing_to_choose_is_disabled_as_the_drawn_menu_has_it() {
        let command = |id: &str, enabled: bool| {
            MenuEntry::Command(Command::with_id(id, id, None).enabled(enabled))
        };
        let any = super::enabled::any_enabled;
        assert!(!any(&[command("save", false), MenuEntry::Separator]));
        assert!(any(&[command("save", false), command("copy", true)]));
        let nested = MenuEntry::submenu("More", [command("copy", true)]);
        assert!(any(&[command("save", false), nested]));
        assert!(!any(&[MenuEntry::submenu(
            "More",
            [command("save", false)]
        )]));
    }
}
