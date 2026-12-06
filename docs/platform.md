# Running on a desktop

What the host (`glassmere-winit`, re-exported by `glassmere`) provides around the view: windows, graphics choice, touch, drag and drop, native services and the development runner.

## Starting

`run(options, app)` runs an `App`; `run_with(options, state, view)` is the shorter form whose message is an `Action<S>`. `AppOptions` carries `title`, `size`, `background`, `theme`, `stylesheet`, `direction`, `caret_movement`, `reduced_motion`, `decorations`, `resizable`, `min_size`, `max_size`, `placement`, `devtools`, `graphics`, `gpu`, `frame_limit`, `app_id`, `icon` and `pressable_cursor`. `min_size` and `max_size` bound how far the window can be dragged, in logical pixels, and are inherited by the windows the application opens. `pressable_cursor` is the pointer over a button, a check box, a tab or a link: a hand by default, and `Cursor::Default` is the arrow a browser shows there. The defaults are a 900 by 650 window that follows the system theme with the inspector available.

`App::save_state` and `glassmere::hot::saved_state` carry a string across a restart under the development runner. Outside it they do nothing.

## Windows

`Effects::open_window(WindowRequest { title, size, modal_owner })` returns a `WindowId`; `view_window(id, ui)` declares it and `window_closed(id, effects)` reports it closing. Every window shares one `update`, one device and one renderer, each with its own focus and IME target. `Effects::in_window` addresses an effect to a window, `close_window` closes one, and `window_command` sends a `WindowCommand` (`Close`, `Minimize`, `ToggleMaximize`, `Drag`, `Resize`) to the host.

`AppOptions::placement` is `Placement::System`, `Centered`, `WithOwner` or `Named(screen)`. A window the application opens takes the main window's options except its own title and size and its placement, which is `Placement::WithOwner` when its `WindowRequest` has a `modal_owner` (centred on the screen winit says the owner is on) and `Placement::System` otherwise. winit 0.30 has no query for the pointer's position, so `Centered` (and `WithOwner` without an owner) uses the last position winit reported inside one of the application's windows whose pointer has not left it, and the primary screen when there is none, which is always the case for the first window; the host moves the window with `Window::set_outer_position`, which winit's documentation lists as unsupported on Wayland; nothing here was run on Wayland. Each window follows the scale factor of the screen it is on. A window with a `modal_owner` blocks input to its owner; only Windows gives it true owned-window behaviour. Windows share one graphics policy.

`AppOptions::window_state` names a file where the main window keeps its size, position and maximized state between runs, so it opens where the user left it; the application picks the place, usually its configuration directory. A missing or damaged file, or a position that is no longer on any screen, opens the window from `size` and `placement`. Windows the application opens later do not use it. Wayland does not tell an application where its window is, so there only the size and the maximized state are kept. `examples/application.rs` uses it.

`Effects::set_zoom(zoom)` zooms every window's view, as a browser's zoom does: at 1.25 the window lays out at four fifths of its logical size and draws everything a quarter bigger, text, images and hit areas alike, so nothing has to be scaled by hand. It is clamped to `MIN_ZOOM` (0.5) and `MAX_ZOOM` (3.0), and `Ui::zoom` reads it. With `AppOptions::zoom_keys`, Ctrl (Command on macOS) with `=` or `+`, `-` and `0` zoom the focused window through `ZOOM_STEPS` and back to 100%, after the application's own shortcuts on those keys; `zoom_step` gives the same steps to a menu or buttons of the application's own. The zoom multiplies the screen's scale factor, so it follows a window from one screen to another, while the window's own size, `min_size`, `max_size` and `window_state` stay in the screen's logical pixels, so at 200% a window at its minimum size gives the view half that room. A window the application opens starts at its owner's zoom. The keys are the characters `=`, `+`, `-` and `0` that the layout types with Ctrl held: on a layout where a digit needs Shift, such as French AZERTY, Ctrl+0 does nothing, and the application's own control is the way back to 100%. `examples/theming.rs` has the keys and buttons.

`Ui::dialog` is the in-window form: a layer over the content, modal with a scrim or floating, with `DialogOptions` for `title`, `width`, `modal`, `dismissible` and the panel's `style`. A modal dialog traps focus and is reported to assistive technology as modal.

### Title bar

`AppOptions::decorations = false` removes the system frame. `Ui::title_bar` is a strip that moves the window and maximizes on a double press, `Ui::window_buttons` draws minimize, maximize and close, and `Ui::resize_frame(thickness)` places the resize grips. `Ui::window()` reports whether the window is maximized or focused, as the host read them just before the declaration. `decorations` is read when the window opens. `Ui::window_buttons_with(WindowButtons::new().width(52.0).height(Length::Percent(1.0)), on_command)` draws the same buttons at a size of your own, for a title bar taller than the default 30 px, with each button as tall as the bar (the title bar needs a height of its own). Placing a title bar or an `AppBar` also places resize grips of 6 px around the window at the end of the view. Full screen is not a window command.

On Windows the `glassmere-win32` crate answers the system's hit test over the minimize, maximize and close buttons of a title bar the application draws, which is what lets Windows 11 offer its snap layouts over the maximize button, and hands the pointer movements and presses Windows reports there back to the view as ordinary pointer events. It is the only crate whose library code has unsafe code: one window procedure, and with the `menu` feature the attachment of the window's menu bar.

## Graphics

The wgpu renderer tries one compiled backend at a time (Metal, Direct3D 12, Vulkan, OpenGL, filtered by platform), restricted by `WGPU_BACKEND` if set. `GraphicsOptions { backend, max_resource_bindings, maximum_frame_latency, memory_policy }` defaults to `GraphicsBackend::Auto`, 4,096 bindings, a latency of one frame and `GpuMemoryPolicy::Compact`. An explicit backend overrides `WGPU_BACKEND` and is the only graphics API tried. If no backend can start, whether it was chosen or not, the window prints what failed and falls back to the CPU renderer. `AppOptions::gpu` registers the application's own drawing for `Primitive::Custom` rectangles; see [renderers](renderers.md).

`GraphicsBackend::Cpu` or `GLASSMERE_RENDERER=cpu` paints with `CpuRenderer` through softbuffer. The host falls back to it on its own, after printing what failed, when no graphics backend can be started. `GraphicsOptions` other than the backend mean nothing to the CPU path, and a custom GPU draw leaves its rectangle empty.

## Environment variables

| Variable | Effect |
| --- | --- |
| `GLASSMERE_RENDERER=cpu` | Paint with the CPU renderer. |
| `WGPU_BACKEND` | Restrict the wgpu backends tried, as a comma list. |
| `GLASSMERE_INSPECT` | Open the inspector window at start, whatever the variable is set to, for a window whose `devtools` option is on. By default that is a window of a debug build; a release build has to set `AppOptions::devtools`. |
| `GLASSMERE_SYSTEM_MOTION=off` | Do not ask the system for its reduced-motion preference. |
| `GLASSMERE_STARTUP` | Print how far startup had got at each step. |
| `GLASSMERE_HOT_STATE`, `GLASSMERE_HOT_STOP` | Set by `glassmere-dev`; not for hand use. |

With the `diagnostics` feature, `GLASSMERE_MEMORY_TRACE` traces memory, for measuring: it prints a checkpoint to standard output at each startup stage and waits for a line on standard input before going on.

## Input

**Pointer and keyboard** arrive in logical pixels. Ctrl with the wheel zooms the `gesture_area` under the pointer, by a factor of e^0.1 (about 1.105) per notch; where there is none the wheel scrolls as usual. A trackpad pinch or rotation, which winit reports on macOS, arrives as `Event::Zoom` and `Event::Rotate` and applies to the `gesture_area` under the pointer too.

**Touch.** Every contact is a pointer of its own (`Event::Touch` with `TouchPhase`), so two fingers move two sliders at once and a finger and the mouse do not disturb each other. A tap within 10 px activates; a longer move pans the innermost scroll view, collection or editor under the finger that can move, or drags a slider, split, dock handle or scrollbar. A finger also drives a custom widget that hears the pointer, unless its role is pressed like a button's, and an event area that captures and consumes the pointer; other event areas hear a tap and nothing of a pan. The keyboard and the caret move when the finger lifts, so a pan leaves them alone. Content keeps the speed of the last 100 ms and decays (reduced motion disables it). A 500 ms press without travel selects the word under it in a text field, picks up a drag source, or opens the context menu. Tooltips are never shown for touch. `Context::touches()` lists live contacts with pressure.

`Ui::gesture_area(style, GestureBuilder::new().on_gesture(|g| ..), content)` reports `pan_x`, `pan_y`, `scale`, `rotation`, `center`, `tapped`, `double_tapped`, `swipe`, `pressure` and `active` since the last declaration. One finger pans after the slop and a release inside it is a tap; two fingers scale, turn and pan about the point between them. A third finger moves the picture against whichever other finger has the lowest id. The mouse does not pan a gesture area.

**Drag and drop** is retained in the context. `Ui::drag_source` (with `DragSourceBuilder`) and `Ui::drop_target` (with `DropTargetBuilder`) carry a `DragPayload` (`Text`, `Files` or `Item`) matched by `DropKind`. Space on a focused drag source picks it up and Enter drops it, and the assistive `StartDrag` and `Drop` actions use the same path. Files dropped from the desktop arrive as `Event::DropAt`; successive drops for one target merge. winit reports no drop position, so the drop lands at the last known pointer position. An outgoing drag of `Files` to the desktop is supported on Windows and macOS only and is always a copy. On Windows starting it returns only when the drag is over, so nothing repaints meanwhile.

**Files the system opened the application with** (file associations, command-line paths that exist) are `Ui::opened_files()`.

## Native services (`platform` feature)

Off by default; it adds four dependencies. `Effects::choose_files(FileRequest, |paths| Msg::Chosen(paths))` shows a native dialog (`open`, `open_many`, `save`, `directory`, `with_filter`, `in_directory`, `named`); the paths chosen arrive as the message, an empty list when it was cancelled. `Effects::notify(Notification)` raises a system notification; nothing comes back from it. It is posted under `AppOptions::app_id`. On Windows the first one registers that id for the user, in `HKCU\Software\Classes\AppUserModelId`, with the window's title as the name shown; a name registered already, by an installer say, is kept, and without an `app_id` nothing is written and the notification is labelled "Windows PowerShell". `Ui::set_tray(Some(Tray::new(tooltip).with_icon(image).with_menu(menu)))` adds a tray icon; a tray without a raster image is built without an icon. `Ui::set_menu(Menu)` installs the application menu.

A `Menu` is `MenuEntry::Command`, `Separator` or `submenu`. A menu item is a `Command`: choosing it sends the same message as the button declared with `Ui::command_button`. On macOS the menu is the application's menu bar. `Ui::set_menu` is the application's menu; where it is shown on Windows and Linux follows how the view is composed. `Ui::app_bar(AppBar::new().menu(menu))` is a title bar the view places itself: the window's title (or `AppBar::title`), the menu as flat headings, a gap that moves the window, the three window buttons and the resize edges, drawn in the app's theme with the title dimmed while the window has no focus. Its buttons act on the window without a message for the app to handle, and snap layouts work over its maximize button. Placing an app bar, or the low-level `Ui::title_bar`, turns the system's title bar off for a window that has it, so `decorations = false` is not needed; the window is kept hidden until it has drawn once, so the system's one is never seen. `Ui::menu_bar(&menu)` placed in the body is a bar of its own, under the app bar or under the system's title bar. With neither, and with the system's frame, the menu is the window's own menu bar on Windows, drawn dark or light with the window's theme and opened by Alt or F10; the host leaves it out when the view draws the same menu itself, so it is never shown twice. Linux has no native bar. The drawn bar opens submenus beside their rows to any depth; it has no checkable items, icons or Alt access, and `MenuItem::separator()` is a rule in a dropdown. `Ui::command_menu(label, &menu)` is a menu button with the same dropdown, and `Ui::command_context_menu(&menu, style, content)` is a right-click menu over `content`, for a `Menu` that is not a bar. Without the feature, a file dialog request is answered as if it had been cancelled and a notification is dropped, each with a `tracing` warning, and the menu and tray are not created.

`Command::with_id(id, label, Some(Shortcut::primary('s')))` attaches a shortcut. `Shortcut::primary` is Ctrl, or Cmd on macOS. Shortcuts are single chords; user remapping is `Effects::set_binding(id, shortcut)`, and the application stores the map itself. `Ui::command_palette` lists the commands whose label contains the query, ignoring case, twelve at most, without fuzzy matching.

## Development runner

```sh
cargo run -p glassmere-dev -- [--watch PATH]... [--poll MS] [cargo args] -- [app args]
```

`glassmere-dev` builds the app, runs it, and when a watched `.rs` or `.toml` file changes rebuilds it. After a successful build the running app is asked to stop, saves its state through `App::save_state`, and the new build starts where the old one was, with the window at the same position and size. A failed build leaves the running app alone. The watch defaults to the current directory and the poll to 500 ms, and a poll under 50 ms is raised to 50. Only the main window's geometry and the string `App::save_state` returns are saved; focus and scroll positions are not part of it unless the application includes them.

Files the view reads are reloaded in place: `Ui::watched_text(path)` and `watched_bytes(path)` return the current contents and re-declare when the file's modification time or size changes. A file is read once it has stopped changing for 40 ms, so a save that truncates the file and writes it within that time is not read in between. A file that is empty or missing is read only 500 ms after the change was first seen, and only if it is still so, so a save that leaves it empty for longer is not read in between either; [limitations](limitations.md) lists what that does not cover. The stylesheet and the watched files are looked at every 100 ms for two minutes after the window opens or one of them changes, and every 500 ms after that; image files are looked at every 500 ms and are loaded as soon as a change shows.

## Testing

`glassmere-testing` drives a `Context` with a synthetic text measurer through the same event and action paths as the host. `Harness::app(size, app)` runs an `App` without a window; `find` locates a node by key path, `by_label` by accessible name, and `press`, `action`, `snapshot_accessibility` and the other snapshot methods drive and describe it. See [accessibility](accessibility.md) and [widgets](widgets.md) for examples.
