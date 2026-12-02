# glassmere-core

[![crates.io](https://img.shields.io/crates/v/glassmere-core)](https://crates.io/crates/glassmere-core) [![docs.rs](https://img.shields.io/docsrs/glassmere-core)](https://docs.rs/glassmere-core) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

The retained UI kernel: stable widget identity, reconciliation of each frame's declaration against the tree, flex and grid layout through Taffy, input and focus, collections, text editing state and the accessibility tree. It contains no platform code and forbids `unsafe`; with `default-features = false` it builds without `std`.

Most applications should depend on [`glassmere`](https://crates.io/crates/glassmere), which re-exports this crate. Depend on `glassmere-core` directly to build a host (a different windowing layer), a headless tool or firmware.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere-core = "0.2"
glassmere-scene = "0.2"   # for `Size`, which this crate does not re-export
```

```rust,ignore
use glassmere_core::{Context, MonospaceMeasurer, Ui};
use glassmere_scene::Size;

// A Context holds the retained tree. `run` declares a view against it,
// lays it out and paints it into a scene.
let mut context = Context::new();
context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
    ui.label("Hello");
});
let scene = context.scene();
```

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-core)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
