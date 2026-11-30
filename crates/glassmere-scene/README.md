# glassmere-scene

[![crates.io](https://img.shields.io/crates/v/glassmere-scene)](https://crates.io/crates/glassmere-scene) [![docs.rs](https://img.shields.io/docsrs/glassmere-scene)](https://docs.rs/glassmere-scene) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

Renderer-independent geometry, colours, text measurement traits and the ordered display list (`Scene` and `Primitive`) that Glassmere's layout produces and its renderers consume. `no_std` with `alloc`.

Depend on this crate to write a renderer. [Writing a renderer](https://github.com/glassmere/glassmere/blob/main/docs/renderers.md) describes the contract, including colour handling and damage.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere-scene = "0.2"
```

```rust,ignore
use glassmere_scene::{Color, Primitive, Rect, Scene};

// A scene is a flat list, drawn in order, in logical pixels.
let scene: &Scene = context.scene();
for primitive in &scene.primitives {
    match primitive {
        Primitive::Quad { .. } => { /* a rounded rectangle in one colour */ }
        Primitive::Text { .. } => { /* shape and draw with the measurer the framework used */ }
        _ => {}
    }
}
```

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-scene)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
