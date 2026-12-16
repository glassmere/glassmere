# Troubleshooting

Four things that go wrong early, and how to find out which. Each answer comes from the code, and the pages it points to say more.

## The window does not open

`run` returns a `RunError`, and a `main` that returns it (as the template's does) prints it and exits. Its variants say what stopped: `EventLoop` and `Window` are the operating system refusing, `Gpu` and `Graphics` are graphics that could not be set up, `Render` is a frame that could not be drawn and `Stylesheet` is a sheet that could not be loaded. A stylesheet named by `AppOptions::stylesheet` that does not parse when the window opens ends `run` with this error, and so does one that is missing, unless `AppOptions::stylesheet_text` is set, which is then used in its place; a mistake in that text ends `run` too.

A window starts on the CPU renderer and moves to the GPU only when it needs it; setting `WGPU_BACKEND` gives it the GPU from the start. When graphics are the trouble the window does not stop at the first failure: if no backend can start, it prints what failed and paints with the CPU renderer. Run with `GLASSMERE_RENDERER=cpu` to see whether the rest of the application is fine without the GPU, and with `WGPU_BACKEND` to restrict the backends tried ([platform](https://github.com/glassmere/glassmere/blob/main/docs/platform.md#graphics)).

A window with the system's frame is created hidden and shown after its first frame has drawn, so a first frame that never finishes (a view that blocks, a graphics start that hangs) shows no window at all. `GLASSMERE_STARTUP` prints each startup step with the milliseconds since the start, on standard error; the last line says how far it got.

```sh
GLASSMERE_STARTUP=1 cargo run
```

```powershell
$env:GLASSMERE_STARTUP = "1"; cargo run
```

A build with `#![windows_subsystem = "windows"]` has no console on Windows, so all of these messages go nowhere there. Build without the attribute to read them.

## The window is blank

First separate the renderer from the application: run with `GLASSMERE_RENDERER=cpu`. If the CPU renderer draws what the GPU one does not, the fault is in the graphics stack and the message printed at startup, if any, names it. A custom GPU draw (`AppOptions::gpu`) leaves its rectangle empty on the CPU renderer, which is not a fault.

If both are blank, ask the tree. In a debug build F12 opens the inspector (`AppOptions::devtools: true` in a release build). The **Tree** tab lists every node the view declared, and the **Scene** tab how many scene primitives the last frame held. No nodes means the view declared none; nodes but no primitives means nothing was painted, so look at what hides them, such as `Style::hidden(true)` (stylesheet `visibility: hidden`) or a size of zero.

## A stylesheet error

A sheet that does not parse names the file and the line, in the form `path:line: message`. Text compiled in with `stylesheet_text` is named `stylesheet_text:line: message`. At start it is the error `run` returns. While the program runs, a file that is changed to something that does not parse is reported on standard error as `stylesheet not reloaded: ..`, and the last sheet that did parse stays in force, so a window that has stopped following the file is showing the last good one: read the message.

`style_sheet!("styles/app.style")` parses the file while the crate compiles, so an unknown property is a build error that names the line. A class that is not there is not an error: `ui.class("name")` gives the default style and records a warning, which `Context::style_warnings` returns. Misspelled names are the usual cause. The properties and values the parser accepts are listed in the documentation of `StyleSheet`.

## High CPU

A frame with no input declares nothing, and [performance](https://github.com/glassmere/glassmere/blob/main/docs/performance.md#memory) measured no CPU use in an idle window of the counter example. If your process is busy while nobody touches it, frames are being produced again and again, and the frames themselves say why. The kernel asks for another frame while any node is running a transition or an animation, an exit animation is playing, a fling is coasting, or the last declaration called `Ui::request_redraw`, which a view that calls it every time asks for again for ever.

Open the inspector. The **Frames** tab counts the frames it has recorded; if the count keeps rising with no input, something is asking for them. Switch on **Repaints** and **Damage** over the window to see what is repainted. The **Diagnostics** tab, which a debug build fills in, reports keys that change every frame (`UnstableIds`), a tree that repaints most of itself frame after frame and layout that moves nothing for thirty frames.

Measure a release build (`cargo run --release`), as the numbers on the performance page were. [Performance](https://github.com/glassmere/glassmere/blob/main/docs/performance.md) has what a frame should cost and [profiling](https://github.com/glassmere/glassmere/blob/main/docs/profiling.md) how to check it on your own machine.

Next: [where to go next](next.md).
