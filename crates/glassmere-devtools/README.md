# glassmere-devtools

[![crates.io](https://img.shields.io/crates/v/glassmere-devtools)](https://crates.io/crates/glassmere-devtools) [![docs.rs](https://img.shields.io/docsrs/glassmere-devtools)](https://docs.rs/glassmere-devtools) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

The Glassmere inspector. It records per-window frames and events in ring buffers, captures an inspector model of the target window (node tree, styles, accessibility, scene, GPU and diagnostics), and declares the inspector views as ordinary `Ui` code. It has no platform dependencies, so any host can show it.

**In an application you do not depend on this crate.** The desktop host already embeds it: in a debug build, press **F12** in any Glassmere window, or start with `GLASSMERE_INSPECT=1`. A release build leaves it out unless the application asks for it with `AppOptions { devtools: true, ..Default::default() }`.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere-devtools = "0.2"   # only when writing a host
```

What the inspector shows:

| Tab | |
| --- | --- |
| Tree | Every node; the selected one shows its key path, kind, bounds, state, style and what the last declaration changed, and is outlined in the target window |
| Accessibility | The tree assistive technology sees |
| Events | The input events that reached the window, and whether the window took each one |
| Frames | Declare, layout, paint, shaping, render and total time per frame, with CSV export |
| GPU | Adapter, per-pass GPU time, draw calls and memory |
| Scene | What the window holds on the CPU (nodes, scene primitives, paint caches, images) and the offscreen layers of its last scene |
| State | The reactive store the window passed to `Ui::observe`: its values, what each derived value read, and which moved last |
| Diagnostics | The framework's diagnostics: unstable widget keys, layout that moves nothing, heavy repainting, controls without an accessible name, oversized layers, containers with very many children, files that could not be read, missing fonts, and misuse of the API |

A host records frames in a `Recorder`, captures an `InspectorModel` from the inspected window's context before declaring the inspector, and applies the `InspectorResponse` back; `glassmere-winit` is the reference.

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-devtools)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
