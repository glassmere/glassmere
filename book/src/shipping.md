# Shipping

What changes between `cargo run` and a program other people install. Glassmere has no packaging, signing or update tool of its own: the installer, the signature and the way a new version arrives are the platform's and yours. What the framework does decide is below.

## Put what the program needs inside it

A program that is copied to another machine finds nothing beside it that the build machine had. `env!("CARGO_MANIFEST_DIR")` is a place on the machine that built it, so use it only for development, as [themes](theming.md) does for the stylesheet. Everything else can be compiled in:

- **The stylesheet:** `AppOptions::stylesheet_text` with `include_str!`.
- **Fonts:** `font_family` names a family the system has installed, or one the program ships in `AppOptions::fonts`, compiled in with `include_bytes!`, which looks the same on every system. Look at the bold and the italic text of the release build before you rely on a font that ships only a regular face.
- **Images:** `glassmere::image::decode` turns the bytes of a PNG, JPEG, WebP, GIF or SVG into an `Image` that `Ui::image` shows. `Ui::image_file` opens a path at run time instead, and a relative path is relative to the working directory the program was started in, which is not necessarily the folder it is installed in.
- **The window icon:** `AppOptions::icon` is an `Image`, used on Windows and X11. A Wayland compositor takes the icon from the `.desktop` file that `AppOptions::app_id` names, and macOS from the application bundle, which the installer makes.

```rust,ignore
{{#include ../snippets/examples/shipping.rs:options}}
```

`app_id` is also what a notification is posted under (on Windows the first one registers the id for the user, unless an installer registered it already) and what tells two instances of the program apart when `single_instance` is on. Pick one string and keep it across versions. `window_state` is a file that keeps where the window was, and the program chooses the place, usually its configuration directory.

A program that opens documents gets the files the system opened it with (a file association, or a path on the command line) from `Ui::opened_files()`. Nothing in the framework registers an association, so that is set up outside the program.

## Fewer bytes and no console

`Cargo.toml` of the program, not of the framework:

```toml
[profile.release]
lto = "fat"
codegen-units = 1
strip = true
```

A program made from the template has this, and a list of `[profile.release.package]` entries that build the crates which matter little to the time of a frame for size; copy the list from [templates/app/Cargo.toml](https://github.com/glassmere/glassmere/blob/main/templates/app/Cargo.toml). Together they take a minimal Windows program from 15.0 MB to 10.0 MB, and a Linux one from 27.0 MB to 12.9 MB ([performance](https://github.com/glassmere/glassmere/blob/main/docs/performance.md#footprint)). The link takes longer, and `strip = true` removes the names that a profiler or a backtrace needs, so take it out to measure your program ([profiling](https://github.com/glassmere/glassmere/blob/main/docs/profiling.md)). Do not set `panic = "abort"`: the framework catches a panic in a job and in an image decoder so that one bad file or job does not end the program ([architecture](https://github.com/glassmere/glassmere/blob/main/docs/architecture.md#threads-panics-and-failures)), and with `abort` nothing is caught.

The default features include `images`, which is nearly all of the size difference between the default build and `default-features = false, features = ["desktop"]` (25.1 MB and 20.5 MB stripped on Linux). A program that shows no image files can leave it out. The inspector is off in a release build already; `AppOptions::devtools` keeps it.

### Without the GPU renderer

The `desktop-cpu` feature in place of `desktop` paints every window on the CPU and leaves wgpu out of the program:

```toml
[dependencies]
glassmere = { version = "0.2.1", default-features = false, features = ["desktop-cpu", "derive", "images"] }
```

With the template's profile and without `derive` and `images`, the minimal program is then 5.73 MB on Windows instead of 10.02 MB, and 9.47 MB on Linux instead of 12.87 MB. The windows and widgets are the same, and `glassmere::render`, `GpuSetup`, `AppOptions::gpu` and `RunError::Render` are not there. What it costs is the processor time of painting, which grows with the size of the window and how much of it changes. `platform`, `diagnostics` and any dependency that asks for `desktop` bring wgpu back; `cargo tree -i wgpu` says who does. Delete the profile entries Cargo then warns about.

On Windows a program with a window should not open a console as well. Put this at the top of `main.rs`:

```rust,ignore
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
```

The messages the host prints on standard error (a failed graphics start, a stylesheet that did not reload) then go nowhere, so a program that ships this way should report a `RunError` from `run` some other way, such as a log file.

## Licences

Glassmere is under the Apache License 2.0 (`LICENSE`); read its terms for what distributing a program that contains it asks of you. The crates it depends on carry their own: `deny.toml` lists the ones the framework's own dependency graph may have (Apache-2.0, MIT, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0, Unlicense, 0BSD, CC0-1.0, BSL-1.0, MIT-0 and Apache-2.0 with the LLVM exception), and CI checks it with `cargo deny`. Your program adds dependencies of its own, so list the whole graph of your own build, with a tool such as `cargo deny` or `cargo metadata`.

Two things need a notice of their own. The icons of `glassmere::icons` are from Lucide, under the ISC licence, whose text asks that the notice appear in copies; it is in `crates/glassmere/icons/LICENSE-Lucide.txt`. And a font you ship through `AppOptions::fonts` comes with a licence of its own; keep its notice with the program.

## Before you send it

- Run the release build, not the debug one, on a machine that does not have your tools. [Troubleshooting](troubleshooting.md) is for what fails first.
- Start it from a shortcut or a file manager, not from the project folder, to find what still reads a relative path.

Next: [troubleshooting](troubleshooting.md).
