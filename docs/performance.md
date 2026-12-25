# The performance model

What makes a frame expensive here, what it costs, and how to see it. [Measuring and profiling](profiling.md) is how to check a number here on your own machine and find where a frame's time goes. The numbers were measured on Windows 11 with a 24-thread Ryzen and an RTX 3070 and are orders of magnitude, not guarantees.

## The five phases of a frame

A frame runs the view, reconciles what it declared against the retained tree, lays out what moved, paints what changed and hands the scene to a renderer. Each phase can be skipped.

| Phase | Runs when | What makes it expensive | What to do about it |
| --- | --- | --- | --- |
| Declare | When something the view reads may have changed, for example when a message reached `update` (unless `App::view_state` says it changed nothing the view reads), input arrived that no handler answers, the window changed size, `Ui::request_redraw` was called, or hover, focus or a press moved on or off a widget the view observed. A frame that only runs an animation, moves the pointer between widgets the view did not observe, or takes a wheel step over a plain scroll area does not run the view. | The view itself, plus one `Element` for each widget or container it declares. | `Ui::memo` skips a subtree whose state has not changed. `App::view_state` skips the whole view after a message that changes nothing it reads, and `Ui::bound_label` keeps a label current without it (see [state](state.md#declaring-nothing)). Virtualized collections declare only what is visible, whatever the model's size, and of that only the rows that changed when the model gives `ListModel::row_revision`. |
| Reconcile | With the declaration. | Matching each declared key with the retained child in the same place, and, once one is not there, with a map of the children not yet matched. | Stable keys. A key that changes every frame destroys and recreates the node, and its scroll offset, focus and animation state with it. |
| Layout | Only when a declaration changed something layout depends on: size, spacing, text that measures differently. | Taffy, which keeps what it computed for subtrees that did not change, plus the text measurer. | Do not change sizes for a cosmetic state. A colour change alone never reaches layout. |
| Paint | When anything changed that is drawn: layout, colour, text, focus, hover. | One chunk per node; a node whose paint did not change reuses the chunk it had. A node that moved is painted again, except the rows of a list, tree or grid and the labels, pictures and cells in them, which a scroll only moves. | The inspector's Repaints checkbox outlines what repainted. |
| Present | When the scene changed. | Uploading the buffers of a changed scene and drawing; where the renderer honours damage, only the damaged regions are cleared and drawn. | Nothing. The context reports the damage. |

A node that its ancestors clip away is not painted, nor is what is inside it, so a long list in a scroll area paints what shows. The exceptions are a popup or popover, a node that is animating, has a transform, a shadow or less than full opacity, and a node that is `Style::unclipped`. A clipped row is still declared, laid out and kept in the tree: a wheel step over a long list declares nothing, but the view declares every row each time it runs. A menu, drop-down list or list of suggestions with more than 100 items declares only the rows in view by itself. For a long list, use a virtual list, which declares only the rows in view (and, with `ListModel::row_revision`, only those of them that changed or came into view), or put the rows in a `Ui::memo` so that the view does not declare them again while they are unchanged.

Text shaping happens inside declare, layout and paint rather than beside them, and is timed separately, so a frame that is slow because of text says so.

## What a frame costs

From `cargo run -p glassmere-bench --example bench --release`, which runs a table, a tree, a text file, an animation and an `App`'s idle, hover and click batches headlessly, without a GPU or a font stack, and prints a CSV row for each phase of them (the rows below are its `table,scrolling`, `table,scrolling-unrevised`, `table,far`, `tree,scrolling`, `tree,scrolling-unrevised`, `tree,collapse`, `text,typing` and `animation,transitions` phases), as the mean frame over four runs on a Ryzen 9 3900X under Windows 11:

| Case | Frame | Declared |
| --- | --- | --- |
| A table of 1,000,000 rows, revealing the row ten further on each frame | 0.22 ms | 128 elements, 0.9 kB |
| The same scroll, with a model that gives no `row_revision` | 0.38 ms | 373 elements, 2.5 kB |
| The same table, jumping to a random row each frame | 0.48 ms | 335 elements, 2.4 kB |
| A tree of 100,000 nodes, all expanded, revealing the row ten further on each frame | 0.11 ms | 67 elements, 0.6 kB |
| The same scroll, with a model that gives no `row_revision` | 0.14 ms | 139 elements, 1.2 kB |
| The same tree, collapsing and expanding a branch | 0.26 ms | 131 elements, 1.0 kB |
| A 3.2 MB text file, typing in it | 36 µs | 2 elements |
| 400 elements, all animating | 46 µs | 401 elements, 3.1 kB |

A grid whose model gives `row_revision` also keeps its header while its columns, their labels and the sort stay, when the handler given to `Ui::data_grid` captures nothing (a function, or a closure such as `Msg::Grid`): a handler that captures a value is one the header would keep from an earlier frame, so with one the header is declared on every frame. A kept header sends the messages the handler made when the header was declared, so such a handler has to make its message from its argument alone.

A frame with no input declares nothing: the example's `still` phases (table, tree and text) and its `app,idle` and `app,hover` phases report 0 elements, and the example stops if one of those frames declares. The `open` phases (table, tree and text) are the opposite: the first frame of the scenario, timed alone as a single sample, so its mean and p95 are the same number; it declares everything for the first time (353 elements for the table, 131 for the tree and 2 for the text file in a run here) and the example stops if it declares nothing. Every other phase times 30 frames (120 for the animation) after one that is thrown away. The Declared column of the first table is the last frame of its phase, beside a mean over all of them: of the animation's 120 frames 6 declare, and the last is one of them, so its p95 is not meaningful; the tree's collapse alternates collapsing and expanding a branch, and the last frame is an expand. The same benchmark on one other machine (four cores at 2.1 GHz, with other builds running beside it), as the mean frame over three runs of each version:

| Case | 0.1.7 | 0.1.8 |
| --- | --- | --- |
| A table of 1,000,000 rows, scrolled | 1.12 to 1.33 ms | 0.55 to 0.68 ms |
| The same table, jumping to a random row | 1.35 to 1.67 ms | 0.86 to 0.89 ms |
| A tree of 100,000 nodes, scrolled | 0.35 to 0.63 ms | 0.17 to 0.21 ms |
| 400 elements, all animating | 0.41 to 0.47 ms | 0.13 to 0.14 ms |
| A 3.2 MB text file, typing in it | 8.0 to 9.2 ms | 25 to 28 µs |
| The tree, collapsing and expanding a branch | 3.7 to 6.0 ms | 3.7 to 4.2 ms (the application's model, unchanged) |

Two things to read out of that table. First, size costs nothing that is not on screen: a million rows and a hundred thousand nodes declare a few hundred elements, because only the viewport is realized. Second, the tree's collapse, once the slow case, is not any more: `TreeModel::set_expanded`, which `update` calls, works out only the rows under the branch it opens or closes, not the visible order of all 100,000 nodes.

### A frame's budget

The time between two frames is 1000 ms divided by the refresh rate: 16.7 ms at 60 Hz, 8.3 ms at 120 Hz and 6.9 ms at 144 Hz. The desktop host presents with `GpuPresentMode::Fifo` by default (`GraphicsOptions::present_mode`), in step with the display, so a frame that takes longer than that interval is shown a refresh late. Everything has to fit in it: `App::update` for the batch (application code, which no phase below includes), then `FrameStats::declare`, `layout` and `paint`, then the renderer. `shaping` is the part of those three spent in the text measurer, so it is not added again. The Frames tab shows the same split per frame, with the render time beside it.

Read against the table above, whose frames are `update` and the kernel's phases with no renderer: the 0.48 ms of the table that jumps to a random row is 3% of a 60 Hz interval and 6% of a 120 Hz one, and the 0.26 ms of the tree's collapse is 2% and 3% of them. The numbers are those of one machine, so take the share from your own run ([profiling](profiling.md)), not from this page. When a frame goes over, the largest of declare, layout, paint and render says which row of the table of phases to read.

## Startup

`GLASSMERE_STARTUP=1` makes the desktop host print a line `GLASSMERE_STARTUP <step>_ms=<time>` for each step of startup, with the time since `run` was called. By default the device is made at start (`GraphicsBackend::Auto`), and there is a line for each of the steps below; a window made with `GraphicsBackend::Adaptive` starts on the CPU renderer and has only `first_frame`. A release build of the counter example on that machine:

| Step | Printed as | Reached at |
| --- | --- | --- |
| Window and graphics instance | `gpu_instance` | 23 ms |
| Adapter chosen | `adapter_detected` | 301 ms |
| Device created | `gpu_device` | 353 ms |
| Surface configured | `presentation_buffers` | 356 ms |
| Renderer, pipelines and fonts | `renderer_and_fonts` | 444 ms |
| First frame on screen | `first_frame` | 491 ms |

A `surface_created` line is printed between the first two steps and is not in the table.

The framework's own share is small: the same example on the CPU renderer, which skips the graphics stack entirely, shows its first frame at 56 ms. The 278 ms between the instance and the adapter are the host creating the surface and calling wgpu's `request_adapter`. `GraphicsBackend::Adaptive` does not wait for them.

### When the GPU is made

`performance/minimal` on an RTX 3070 with Direct3D 12, Windows 11:

| | First frame | Private resident | Idle wakeups |
| --- | --- | --- | --- |
| `Adaptive`, on the CPU renderer | 62 ms | 9.8 MiB | 0 a second |
| `Auto`, the default, on the GPU | 525 ms | 54 to 59 MiB | 87 a second |
| `Adaptive`, after moving to the GPU | | 57 MiB | 88 a second |

What moves an `Adaptive` window, six of the last twelve frames over 4 ms, or over two fifths of the refresh interval where that is less (2.4 ms at 170 Hz), comes from the examples' frame times on the CPU renderer: a full repaint takes 2 to 6 ms in windows up to 1700 by 1075 and 10 to 19 ms at 2560 by 1440, a damaged one 1 to 2 ms and 4 to 6 ms. So a small window with little moving stays on the CPU, and one that is large or repaints much of itself does not.

## Footprint

Release builds of the counter example, which is a whole application:

| Build | Windows | Linux | Linux, stripped |
| --- | --- | --- | --- |
| `desktop`, `derive`, `images`, `syntax`, `fluent` and `regex`, which were the default features of 0.1 | 15.8 MB | 33.8 MB | 25.2 MB |
| The default features: `desktop`, `derive` and `images` | not measured | 33.7 MB | 25.1 MB |
| `--no-default-features --features desktop` | 12.3 MB | 27.8 MB | 20.5 MB |

The Linux builds are x86-64 with Cargo's own release profile, and a Linux binary that is not stripped carries the symbols Windows keeps in a separate file.

Nearly all of the difference is `images`: the host decodes the files of `Ui::image_file` itself, so the decoders are in every desktop application built with the feature, whether it shows an image or not. `syntax`, `fluent` and `regex` are code that only the application calls, and the linker leaves out what nothing calls, so the counter is 0.1 MB larger with them than without. They are opt-in for what they cost to build and not for bytes in the binary: 35 crates on Linux, 39 on Windows and 38 on macOS, which were about a tenth of the processor time of a clean debug build of the counter (39 of 414 seconds on four cores). `derive` is macros and adds nothing at run time.

The `examples` crate of this workspace also enables the `embedded`, `fluent`, `markup`, `regex` and `syntax` features of `glassmere`, so building its counter example there does not give these sizes.

### The release profile

The template's `Cargo.toml` has a `[profile.release]` that builds with fat LTO, one codegen unit and no symbols, and builds the crates that matter little to the time of a frame (graphics, windowing, accessibility and text shaping) for size. The workspace has the same as `[profile.dist]`. The program of `performance/minimal`, built by rustc 1.99.1 on Windows and 1.96.1 on x86-64 Linux, where 1 MB is 1,000,000 bytes:

| Build | Windows | Linux |
| --- | --- | --- |
| `desktop` alone, Cargo's release profile | 14.95 MB | 26.96 MB (21.17 MB stripped) |
| `desktop` alone, the template's profile | 10.02 MB | 12.87 MB |
| The default features, Cargo's release profile | 19.55 MB | 33.00 MB |
| The default features, the template's profile | 13.78 MB | 16.55 MB |

What the size costs in speed, against Cargo's release profile: the headless scenarios of `performance/callgrind.sh` run 2.9% fewer instructions in the geometric mean, and the one that is clearly worse is the CPU renderer's first draw of a large photo, with 39% more. In the `bench` example of `glassmere-bench` on Windows the first frame of a long text takes about 17% longer. Both come from fat LTO, not from the size levels. On the GPU renderer (Direct3D 12, 720 labels) the processor time of a frame that changed is the same within the noise, and of one that did not (an exposure redraw) about 4% longer. With `wgpu-core` at opt-level 3 that frame is 14% shorter than under Cargo's profile instead, and the Windows program 0.8 MB larger.

`panic = "abort"` would save more and is not used: the framework catches the panics of background jobs, and unwinding is what that needs.

## Memory

The counter example in a release build, on the GPU with Direct3D 12 on the same machine, four seconds after launch: about 67 MiB private resident, 109 MiB total resident and 122 MiB private commit, and no measurable CPU while idle. The defaults of `GraphicsOptions` are: backends are tried one at a time and the first that starts is kept, the device is asked for 4 to 16 MiB allocation blocks (`GpuMemoryPolicy::Compact`), the Direct3D 12 descriptor heap is limited to 4,096 bindings (`max_resource_bindings`), and the frame queue is one deep (`maximum_frame_latency`). Each is a field of `GraphicsOptions`, and the `diagnostics` feature adds `GLASSMERE_MEMORY_TRACE`, described in [platform](platform.md). The CPU renderer starts no graphics instance, so an adaptive window that has not needed the GPU has none of this.

## Allocation

A declaration is thrown away once the tree has been reconciled with it. `FrameStats::elements` and `element_bytes` count it: one element for each widget or container the view declared, and the bytes of the named keys and text they carry. The vectors those elements live in are pooled and reused between frames.

What the declaration produces is retained: nodes, their layout and their paint chunks survive from frame to frame and are updated in place, and so do decoded images and shaped text, and the GPU renderer keeps its buffers while the scene is unchanged. There are no widget trait objects; a widget is a variant of an enum, and an application's own widget is a leaf of primitives.

## Seeing it on a running window

F12 opens the inspector. `AppOptions::devtools` is on by default in a debug build only, so set it to `true` in the release build you measure. It has the tabs Tree, Accessibility, Events, Frames, GPU, Scene, State and Diagnostics; these answer questions about cost:

- **Frames** is the profiler: declare, layout, paint, shaping, render and GPU time per frame, with what was created, reused and repainted. `Export CSV` writes the ring buffer, with the element and byte counts in it.
- **Scene** is what the window holds: nodes, text, scene primitives, paint caches and decoded images, and the layers of the last frame with their opacities and whether they are transformed. Layers cost a texture and a pass each.
- **GPU** is the renderer: pass times from the GPU's own clock where the adapter has timestamp queries, draw calls, and memory by category beside the driver's own report.
- **State** is the reactive graph, when the window observes a store: what each derived value read and which one moved last.

The **Damage** and **Repaints** checkboxes under the tabs draw the changed regions and outline the repainted nodes over the window itself.

`tracing` spans at trace level cover the same phases for an application that already collects them: `glassmere.declare`, `glassmere.layout` and `glassmere.paint` in the kernel, and, in the desktop host, `glassmere.frame` around a redraw and `glassmere.render` around the GPU renderer's draw.
