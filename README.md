# Glassmere

[![CI](https://github.com/glassmere/glassmere/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/glassmere/glassmere/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/glassmere)](https://crates.io/crates/glassmere)
[![docs.rs](https://img.shields.io/docsrs/glassmere)](https://docs.rs/glassmere)
![MSRV](https://img.shields.io/badge/rust-1.92%2B-orange)
![License](https://img.shields.io/badge/license-Apache--2.0-blue)
![Status](https://img.shields.io/badge/status-0.2%2C%20pre--1.0-yellow)

**Write the view like immediate mode. Get a retained widget tree without asking for one.**

Glassmere is a native GUI framework for Rust. State is plain Rust and changes in `update`, Elm style. The view is a function that calls `ui.label(..)` and `ui.button(..)` to declare the whole window again after a batch of input that sent messages, and when something else it read has changed, such as the window's size. Underneath, a retained tree matches each declaration to the last one, so widgets keep their identity, layout and paint are redone only for what changed, and the renderer redraws only the rectangles that changed.

```sh
cargo add glassmere
```

```rust
use glassmere::{run, App, AppOptions, Button, Effects, Ui};

#[derive(Clone)]
enum Msg {
    Increase,
}

struct Counter {
    count: u32,
}

impl App for Counter {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Increase => self.count += 1,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.label(format!("Count: {}", self.count));
        ui.button(Button::new("Increase").on_click(Msg::Increase));
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run(AppOptions::default(), Counter { count: 0 })?;
    Ok(())
}
```

Widgets send messages, `update` changes the state, and `view` only reads it. Input is collected into a batch, the batch goes through `update`, and the view runs at most once afterwards, so it always declares the new state. For small programs, `run_with` takes a closure per change instead of a message enum.

## Why this shape

| You write | Glassmere keeps |
| --- | --- |
| A `view` that is a plain function of your state, run again after a batch of messages | Widget identity: focus, scroll offset, selection, undo history and running animations survive each new declaration |
| State in your own structs and enums | Layout, paint and text-shaping caches: a declaration that did not change skips layout and paint |
| Messages and one `update` function | Damage rectangles: a changed label repaints that label, not the window |
| `ui.keyed(id, ..)` where a list can reorder | An accessibility tree (AccessKit), hit testing and focus order, from the same nodes |

Identity comes from where a widget is declared, so a widget behind an `if` does not steal the state of the one after it. [Architecture](docs/architecture.md) explains how declarations are reconciled and what each kind of change invalidates.

## Batteries included

Nothing here is a separate project to find and glue on.

| You want | It is | Try |
| --- | --- | --- |
| To see what the framework is doing | An inspector window: node tree, styles, accessibility, events, frame and GPU timings, diagnostics for mistakes such as unstable keys. [`glassmere-devtools`](crates/glassmere-devtools) | Press **F12** in any example, in a debug build, which is what `cargo run` makes |
| To edit and see | A runner that rebuilds when a `.rs` or `.toml` file changes and restarts the app **with the state its `App::save_state` hands over**. Stylesheets and `.glass` markup files reload in the running app without a rebuild or a restart. [`glassmere-dev`](crates/glassmere-dev) | `cargo run -p glassmere-dev -- -p glassmere-examples --example counter` |
| Tests with no window | A headless harness with finders by accessible label, real input paths and text snapshots of the tree, layout, accessibility and scene. [`glassmere-testing`](crates/glassmere-testing) | [Testing chapter](book/src/testing.md) |
| Other languages | Fluent catalogs with compile-checked keys (the `fluent` feature), right-to-left mirroring, and CLDR numbers and dates through ICU4X (the `icu` feature). [`glassmere-fluent`](crates/glassmere-fluent), [`glassmere-icu`](crates/glassmere-icu) | `cargo run -p glassmere-examples --example localization` |
| Your own GPU drawing | `Ui::gpu_view`: a rectangle of the window handed to your wgpu code, with the scissor set, the target's format and its pointer events. [`glassmere-render-wgpu`](crates/glassmere-render-wgpu) | `cargo run -p glassmere-examples --example shader` |
| A code editor | A virtualized editor over a rope with syntect highlighting (the `syntax` feature), find and replace (regular expressions with the `regex` feature), multiple cursors and diagnostics. [`glassmere-syntax`](crates/glassmere-syntax) | `cargo run -p glassmere-examples --example ide` |
| Big data | Virtualized lists, trees and a data grid: nodes for the rows in view and a few around them, however many rows there are. | `cargo run -p glassmere-examples --example dashboard` |
| Screenshots in CI | A CPU renderer that needs no graphics adapter, compared with the GPU renderer's output by tests that run where an adapter exists (`cargo test -p glassmere-render-cpu --test compare_gpu -- --ignored`). [`glassmere-render-cpu`](crates/glassmere-render-cpu) | [Renderers](docs/renderers.md) |
| A small footprint | A `no_std` kernel and a framebuffer renderer for microcontroller displays. [`glassmere-embedded`](crates/glassmere-embedded) | [Embedded](docs/embedded.md) |

`unsafe` is forbidden in every library crate of the workspace except [`glassmere-win32`](crates/glassmere-win32), which holds the Windows-only calls (a window procedure for the snap layouts flyout, the window frame's shadow, the system's animation setting and, with its `menu` feature, the menu bar) and is empty off Windows. Outside it the repository has `unsafe` in two places: the counting allocator in the test of `glassmere-allocations`, and the bump allocator of `examples/embedded-firmware`, which keeps its own lint table.

## Get started

| | |
| --- | --- |
| **Read** | [The Glassmere Guide](book/src/introduction.md): a linear tutorial that builds a task list through state, layout, components, background work, themes and tests. Its programs are files under `book/snippets` that the workspace builds, and the tests of its testing chapter run with the workspace's. |
| **Scaffold** | `cargo generate --git https://github.com/glassmere/glassmere templates/app`: a notes app with a preview window, a theme switch, a live stylesheet, state-keeping hot restart, the inspector and a headless test, [documented here](templates/app/README.md). |
| **Browse** | The [examples](#examples), starting with the three flagships: a mini IDE, a data dashboard and a shader viewport. |
| **Look up** | [docs.rs/glassmere](https://docs.rs/glassmere) for the API, and the [guides](#guides) for how the parts fit. |
| **Ask** | An [issue with the Question form](https://github.com/glassmere/glassmere/issues/new?template=question.yml), and the [showcase](SHOWCASE.md), where apps and widget crates built with Glassmere are listed. |

## Support

Green is used and tested by hand, yellow builds and passes tests but has gaps or has not been tried by hand, red is not there yet. The details are in [known limitations](docs/limitations.md).

**Platforms**

![Windows](https://img.shields.io/badge/Windows-tested-brightgreen)
![macOS](https://img.shields.io/badge/macOS-CI%20only-yellow)
![Linux](https://img.shields.io/badge/Linux-KDE%20tested-brightgreen)

**Rendering**

![wgpu tested](https://img.shields.io/badge/GPU-D3D12%20%7C%20Vulkan%20%7C%20OpenGL-brightgreen)
![wgpu untested](https://img.shields.io/badge/GPU-Metal%20untested-yellow)
![CPU](https://img.shields.io/badge/CPU%20fallback-supported-brightgreen)

**Features**

![Accessibility](https://img.shields.io/badge/accessibility-no%20screen%20reader%20pass-yellow)
![IME](https://img.shields.io/badge/IME-no%20real%20CJK%20test-yellow)
![Touch](https://img.shields.io/badge/touch-injected%20input%20only-yellow)
![Native menu bar](https://img.shields.io/badge/native%20menu%20bar-macOS%20%7C%20Windows-yellow)
![OS drag out](https://img.shields.io/badge/drag%20to%20OS-Windows%20%7C%20macOS-yellow)
![Snap layouts](https://img.shields.io/badge/snap%20layouts-Windows%2011-yellow)

## What is in it

- **Layout:** flex and grid through Taffy, with tracks, explicit placement and spans, min/max, aspect ratio, and alignment and distribution along both axes. Right-to-left windows mirror layout and widgets.
- **Controls:** buttons, checkboxes, radios, switches, collapsible sections, links, selectable text, sliders and range sliders, progress bars and spinners, combo boxes, a calendar and a date picker, menus, password fields, number fields, autocomplete, tabs, split panes, tooltips, popovers, context menus, dialogs, toasts and a command palette.
- **Collections:** virtualized lists, trees and a data grid with sorting, filtering, frozen columns, a cell cursor and typed in-place editing. Also a property grid with `#[derive(Properties)]`.
- **Text:** a single-line field, a virtualized code editor over a rope with syntect highlighting behind the `syntax` feature, find and replace, multiple cursors and diagnostics, and a WYSIWYG rich text editor that saves Markdown. BiDi caret movement and IME composition.
- **Docking:** tab groups in a split tree, floating groups, detached OS windows and a layout the application owns and can save.
- **Styling:** theme tokens with dark and light themes that follow the OS, inherited text properties, per-state overrides and stylesheets that reload while the app runs. Transitions, enter and exit effects, layout animation and keyframes.
- **Images and shapes:** PNG, JPEG, WebP, GIF and SVG decoded off the UI thread, with nine-slice backgrounds, and filled and stroked vector paths for widgets of your own.
- **Localization:** Fluent catalogs behind the `fluent` feature, a compile-time checked `tr!`, and CLDR number and date formatting through ICU4X behind the `icu` feature.
- **Input:** keyboard focus scopes, multi-touch with inertia and gestures, drag and drop within and between windows, and files dragged out to the OS.
- **Tooling:** an F12 inspector window (tree, styles, accessibility, events, frame and GPU timings, diagnostics), a headless test harness with semantic finders and snapshots, and `glassmere-dev`, which rebuilds and restarts the app and keeps the state it saves.
- **Accessibility:** every node is published through AccessKit with its role, and with its name, value and actions where it has them.

## Examples

Each `.rs` file in [`examples/`](examples) is one runnable app:

```sh
cargo run --example counter
cargo run -p glassmere-examples --example ide
cargo run -p glassmere-examples --example platform --features platform
```

| Example | Shows |
| --- | --- |
| `ide` | **Flagship.** A mini IDE: file explorer tree, dock tabs of open files, syntax highlighting, find and replace, lint diagnostics with problems and outline panels, and a status bar. Press F12 for the inspector. |
| `dashboard` | **Flagship.** A data dashboard: a 12,000-row sortable, filterable data grid, a live event list fed by a worker thread, KPI tiles, progress bars and a theme switch. |
| `shader` | **Flagship.** A custom wgpu shader viewport drawn with WGSL through `AppOptions::gpu` and `Primitive::Custom`, beside ordinary sliders and a play/pause switch. |
| `counter` | A counter with keyed items that reorder, a text file the view watches (`examples/counter-motd.txt`), and state that `glassmere-dev` keeps across a restart. |
| `bindings` | A form whose fields are bound to the state, with no message per field. |
| `controls` | Text editing and the standard controls. |
| `application` | 50,000-row list, tree and grid, commands, drag and drop, two windows. |
| `workbench` | Scrolling, components, a custom control and updates from a worker thread. |
| `layout` | Grid tracks and placement, alignment, aspect ratio. |
| `bound` | A view that is skipped: `App::view_state` and bound labels, with a count of how often the view ran. |
| `memo` | A subtree that is skipped: a 500-row list in `Ui::memo`, with a count of how often it was declared and a switch to compare. |
| `paths` | Stroke joins, caps and dashes, both fill rules and gradient fills, drawn by a widget of your own. |
| `theming` | Themes, OS appearance and a stylesheet edited while running (`examples/theming.style`). |
| `dialogs` | Modal and non-modal dialogs, focus scopes, a native modal window, a command palette. |
| `panes` | Tabs, split panes, tooltips, context menu, popover. |
| `animations` | Transitions, enter and exit, layout animation, keyframes. |
| `docking` | Dockable panels, floating groups, detached windows. |
| `editor` | Rich text with links and the code editor. |
| `richtext` | The WYSIWYG editor. |
| `grid` | The data grid with 2,000 editable rows. |
| `properties` | A property grid editing a card. |
| `images` | Image formats, fit modes, tinted icons, dragging a file out. |
| `gestures` | Pan, pinch and rotate. |
| `localization` | Fluent catalogs and switching language at run time. Add `-p glassmere-examples --features icu` for CLDR formatting. |
| `dates` | A calendar, date pickers and a two-month period picker with presets over a range of days, with the language and theme switched at run time. Add `-p glassmere-examples --features icu` for CLDR dates. |
| `tasks` | Cancellable background jobs. |
| `reactive` | The optional signal store. |
| `titlebar` | A window that draws its own title bar. |
| `windows` | Several windows sharing one app. |
| `platform` | File dialogs, notifications, tray and menu. Needs the `platform` feature, as above. |
| `embedded` | The firmware of [`examples/embedded-firmware`](examples/embedded-firmware) in a window, drawn by the embedded renderer. |
| `markup` | A view written in [`examples/markup.glass`](examples/markup.glass), reloaded as the file changes. |
| `dials` | [`examples/dial-widget`](examples/dial-widget): a custom widget crate built only on the public API. |

To work on an app with hot restart:

```sh
cargo run -p glassmere-dev -- -p glassmere-examples --example counter
```

To preview and edit a markup view:

```sh
cargo run -p glassmere-designer -- examples/markup.glass
```

## Guides

| Guide | |
| --- | --- |
| [The Glassmere Guide](book/src/introduction.md) | From an empty directory to a tested, themed app, one chapter at a time. |
| [Migrating from 0.1](MIGRATION.md) | Every breaking change in 0.2, with the compiler's message and the fix. |
| [Architecture](docs/architecture.md) | How a frame works and what invalidates what. |
| [Extending](docs/extending.md) | Adding a widget, a style property, a renderer primitive, a platform request, a message string, a host, a role or an action, and why the framework is built as it is. |
| [Writing a host](docs/hosts.md) | What a host owns, the turn it runs and what it answers. |
| [State](docs/state.md) | Where state lives, threads, docking layouts and the reactive store. |
| [Widgets](docs/widgets.md) | The built-in controls and writing your own. |
| [Styling](docs/styling.md) | Styles, themes, stylesheets, motion and direction. |
| [Coming from the web](docs/from-the-web.md) | CSS to `Style`, the defaults that differ from a browser's, and where behaviour differs. |
| [Markup and the designer](docs/markup.md) | Views in `.glass` files, live reload and the visual editor. |
| [Text](docs/text.md) | Fields, editors, IME, clipboard and localization. |
| [Platform](docs/platform.md) | Windows, graphics backends, input, native services and the dev runner. |
| [Testing the desktop host](docs/host-testing.md) | What CI checks on a real desktop, and the checklist for each release. |
| [Accessibility](docs/accessibility.md) | What each node exposes and how to test it. |
| [Performance](docs/performance.md) | What a frame costs and how to see it. |
| [Measuring and profiling](docs/profiling.md) | Benchmarks, flamegraphs and where a frame's time goes. |
| [Embedded](docs/embedded.md) | Running on a microcontroller: `no_std`, framebuffers, bitmap fonts. |
| [Renderers](docs/renderers.md) | The scene contract and writing a renderer. |
| [API stability](docs/api-stability.md) | What is public and how it changes. |
| [Known limitations](docs/limitations.md) | What does not work yet. |

## Crates

| Crate | |
| --- | --- |
| `glassmere` | The facade; most apps depend only on this. |
| `glassmere-core` | Retained tree, layout, input, collections, text editing and semantics. No platform code. |
| `glassmere-widgets` | The built-in widgets, as methods on `Ui` through the `UiWidgets` trait. |
| `glassmere-scene` | Geometry, colours and the display list. |
| `glassmere-text` | Font loading and shaping on cosmic-text, shared by both renderers. |
| `glassmere-render-wgpu` | The GPU renderer. |
| `glassmere-render-cpu` | A software renderer for headless use, screenshots and as a fallback. |
| `glassmere-embedded` | A `no_std` renderer and app loop for microcontroller displays: plain framebuffers, bitmap fonts. |
| `glassmere-winit` | Windows, input, AccessKit and presentation. |
| `glassmere-win32` | Windows 11 snap layouts, the frame shadow and the native menu bar. The only library crate with `unsafe`. |
| `glassmere-image` | Image decoding and the background loader. |
| `glassmere-fluent`, `glassmere-icu` | Localization. |
| `glassmere-syntax` | Syntax highlighting for the code editor. |
| `glassmere-derive` | `#[derive(Properties)]`, `tr!` and `style_sheet!`. |
| `glassmere-devtools` | The inspector. |
| `glassmere-testing` | Headless test harness. |
| `glassmere-dev` | The hot-restart runner. |
| `glassmere-allocations` | The test that counts what a batch allocates, with a counting global allocator. Not published. |
| `glassmere-bench` | Benchmarks and the profiling runner. Not published. |
| `glassmere-markup` | Views read from `.glass` markup files at run time. |
| `glassmere-designer` | Live preview and visual editor for markup files. |

## Building

Rust 1.92 or newer. Linux needs the windowing packages winit uses; on Debian or Ubuntu:

```sh
sudo apt-get install libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libx11-dev libxcursor-dev libxi-dev libxrandr-dev
```

The `platform` feature needs nothing more: file dialogs go through the XDG desktop portal, and notifications and the tray icon (a StatusNotifierItem) over D-Bus.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo test -p glassmere-render-wgpu --test gpu -- --ignored   # needs a GPU
```

Every example except `memo` and the `dials` example of `dial-widget` takes `--smoke`, which opens the window, presents a fixed number of frames (each example sets its own) and exits.

## License

[Apache License, Version 2.0](LICENSE).
