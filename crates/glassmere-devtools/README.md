# glassmere-devtools

[![crates.io](https://img.shields.io/crates/v/glassmere-devtools)](https://crates.io/crates/glassmere-devtools) [![docs.rs](https://img.shields.io/docsrs/glassmere-devtools)](https://docs.rs/glassmere-devtools) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

The Glassmere inspector. It records per-window frames and events in ring buffers, captures an inspector model of the target window (node tree, styles, accessibility, scene, GPU and diagnostics), and declares the inspector views as ordinary `Ui` code. It has no platform dependencies, so any host can show it.

**In an application you do not depend on this crate.** The desktop host already embeds it: press **F12** in any Glassmere window, or start with `GLASSMERE_INSPECT=1`. Turn it off for release with `AppOptions { devtools: false, ..Default::default() }`.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere-devtools = "0.2"   # only when writing a host
```

What the inspector shows:

| Tab | |
| --- | --- |
| Tree | Every node with its key, kind, style and the dirty flags the last declaration set; picking one outlines it in the target window |
| Accessibility | The tree assistive technology sees |
| Events | The input that reached the window, and what it became |
| Frames | Declare, layout, paint and render time per frame |
| GPU | Adapter, per-pass GPU time, draw calls and memory |
| Scene | The last frame's paint commands and offscreen layers |
| State | What each derived value in the optional signal store read |
| Diagnostics | Unstable widget keys, layout that moves nothing, near-total repaints, huge containers |

A host records frames in a `Recorder`, captures an `InspectorModel` from the inspected window's context before declaring the inspector, and applies the `InspectorResponse` back; `glassmere-winit` is the reference.

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-devtools)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
