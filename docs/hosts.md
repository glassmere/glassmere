# Writing a host

A host gives a `Context` a window or a screen. It owns the clock, the input and the renderer, and calls the kernel once per turn. The repository has three: `glassmere-winit` (the desktop), `glassmere-embedded` (a firmware loop, see [embedded](embedded.md)) and the `Harness` of `glassmere-testing`. What a host exchanges with the kernel is a set of methods on `Context` and `AppDriver`, listed here in the order a turn uses them. [Architecture](architecture.md) says what happens inside the kernel in between, and [extending](extending.md#adding-a-platform-request) what to change to add a request.

## What a host owns

- A `Context` per window, from `Context::new()`.
- An `AppDriver<A::Message>` per application, from `AppDriver::new(wake)`. `wake` is `Fn() -> bool + Send + Sync + 'static`. Jobs, channels and `MessageSender` call it from other threads after they queue a message; it asks the host for a turn, and answers whether the host is still there. Without the `std` feature nothing calls it.
- A `TextMeasurer`: the renderer's text system on the desktop, `MonospaceMeasurer` in tests, the embedded renderer's own on a device.
- A renderer that draws `Context::scene()`.
- A monotonic clock.
- A `Pacing` per window, when the host drives several windows with `AppDriver::batch_in` and `declare`. `AppDriver::frame` keeps one of its own, for the main window.

## One turn

```rust
let mut context = Context::new();
let mut driver = AppDriver::new(wake);
loop {
    context.set_now(clock.elapsed());
    for event in native_events() {
        context.event(event);
    }
    let stats = driver.frame(&mut app, &mut context, size, &mut measurer);
    if let Some(clip) = context.take_clip() {
        clipboard.write(clip);
    }
    if context.take_paste_request() {
        context.set_clip(clipboard.read());
    }
    for command in context.take_window_commands() {
        window.carry_out(command);
    }
    if stats.scene_rebuilt {
        renderer.draw(context.scene(), context.damage_regions());
    }
    if !context.animating() {
        sleep_until(context.next_wake());
    }
}
```

`native_events`, `clipboard`, `window`, `renderer` and `sleep_until` stand for the host's own parts. `crates/glassmere-core/tests/docs_hosts.rs` runs this turn with those parts played by the test.

1. `Context::set_now` gives the kernel its clock as a `Duration` since the host started. Tooltips, toasts, animations and the filter delay of a grid read it on the next declaration. The kernel does not move it by itself, and `Harness::set_now` leaves it where it is until a test moves it.
2. Answer what an earlier turn asked, before the frame: `set_clip` for a paste, `set_chosen_files` for a file dialog, `set_watched_file` for a watched file, `set_opened_files` for files the OS asked the application to open, and `set_window_info` and `set_window_title` for what the window knows. A host sets `set_window_info` before it declares, and a view reads it through `Ui::window`.
3. Feed input. A native event becomes an `Event` (positions in logical pixels) and goes to `Context::event`, which says whether a declaration or redraw is needed. Input for what the input before it leads to, such as the text typed after the Enter of a field, waits for a later turn with everything after it, and `Context::animating()` is true until then. What a key means depends on what has the keyboard (`Context::accepts_text()` tells a letter that is typed from one that is a shortcut, and `Context::selected_text()` is what a copy takes), and those answer for the input taken so far. So a host asks `Context::event_waits` before it reads a key that was pressed, and runs turns without drawing while the answer is true, as `Application::keyboard` in `crates/glassmere-winit/src/input.rs` does. It draws once after them, also when nothing takes the key. A request from assistive technology goes to `Context::action(node, Action)`, which says whether the node took it. A message from the host's own world goes to `AppDriver::send`.
4. Run the frame. `AppDriver::frame(&mut app, &mut context, size, &mut measurer)` is one batch for a single window. The messages sent with `AppDriver::send`, the ones the input became through the handlers the last declaration left on the nodes, and what arrived since the last batch (toast actions, the clipboard, a file dialog, jobs and channels) are collected, `App::update` runs on each in order, and the view is declared if it is due, laid out and painted. `size` is the window in logical pixels, so a host divides its physical size by the scale factor. The returned `FrameStats` says what was done; `scene_rebuilt` says whether there is a new scene. `App::init` runs at the first batch.
5. Take what the view asked of the host, after the frame (the table below).
6. Draw `Context::scene()`, the primitives in painter order. `Context::damage_regions()` is the logical area that changed in the latest declaration, as at most eight rectangles, and is the change of that declaration alone. A host that declares several times before it presents accumulates the rectangles itself, and the desktop host passes none, which means the whole surface, when they cannot be relied on (see [architecture](architecture.md#invalidation)).
7. Sleep. While `Context::animating()` is true another turn is due; the desktop host asks for it after presenting, so the display paces it. Otherwise the host waits for the next input or message, or until `Context::next_wake()`, which is a time on the `set_now` clock and is `None` when nothing is timed.

### Several windows

A host with several windows keeps a `Context` and a `Pacing` for each. A turn then runs `AppDriver::batch_in(window, &mut app, &mut context)` on a window's context, which returns how many messages there were and whether every window's view is due (when it is, the host calls `Pacing::invalidate` on each window's), and `AppDriver::declare(..)` after it, with that window's `Pacing`. `AppDriver::awaiting()` names the windows that have something aimed at them and need a frame, `take_windows()` the windows `update` asked to open and close, and `window_closed`, `close_requested`, `exiting` and `launched_again` tell the application what happened outside. `View` in `crates/glassmere-winit/src/desktop.rs` is the model.

## What a host answers

| The context offers | The host does |
| --- | --- |
| `take_clip` | puts it on the clipboard |
| `take_paste_request`, `set_clip` | reads the clipboard and answers with `set_clip`, which asks for a turn of its own |
| `take_window_commands` | moves, resizes, minimizes, maximizes or closes the window |
| `take_file_request`, `set_chosen_files` | puts up the dialog and answers with the paths, an empty list when it was cancelled |
| `take_notifications` | posts them, in the order they were asked for |
| `take_menu`, `menu_drawn` | builds the window's own menu, unless the view drew it itself |
| `take_tray` | installs the tray icon for `Some(Some(tray))` and removes it for `Some(None)` |
| `wants_frameless` | turns the system's title bar off for a window whose view placed one of its own |
| `watched_paths`, `set_watched_file` | loads each file, watches it and reports a change or a read error |
| `request_hot_save`, `take_hot_state` | asks for the application's saved state before a development restart and takes it |
| `AppDriver::take_windows` | opens and closes the windows `update` asked for |

A host that cannot do one of these does not, and the request goes unanswered: the embedded host and the test harness take none of them. [Platform](platform.md) says what the desktop host does and [limitations](limitations.md) what has not been tried.

## Threads

`Context` holds `Rc`s and `App` is not required to be `Send`, so the host calls `Context`, `AppDriver` and the `App` from one thread, and `wake` is what other threads call. [Architecture](architecture.md#threads-panics-and-failures) lists the threads the framework starts.

## Reading the real thing

- `crates/glassmere-core/tests/support/mod.rs` has `Host`, the smallest host: a `Context`, an `AppDriver` and an `App`, with `frame` as one batch.
- `crates/glassmere-embedded/src/ui.rs` is a whole host in under 200 lines (`EmbeddedUi::update` is one turn), and [embedded](embedded.md#the-loop) shows the loop around it.
- `crates/glassmere-winit/src/application/redraw.rs` is a desktop turn: `set_now`, `set_window_info`, the images and system settings that arrived, the frame (`View::frame`, which runs the driver's batch and declaration), the clipboard, then presenting. What `update` asked of the platform is carried out between frames in `application/requests.rs`.
