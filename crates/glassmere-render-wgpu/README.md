# glassmere-render-wgpu

[![crates.io](https://img.shields.io/crates/v/glassmere-render-wgpu)](https://crates.io/crates/glassmere-render-wgpu) [![docs.rs](https://img.shields.io/docsrs/glassmere-render-wgpu)](https://docs.rs/glassmere-render-wgpu) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

The GPU renderer for Glassmere scenes, on wgpu: quads, gradients, paths, shadows, text, images and offscreen layers, with damage-region repainting and per-pass GPU timings. It knows paint primitives, never widgets.

It also lets an application draw its own wgpu content inside a window: a `Primitive::Custom` rectangle calls back with the device, queue and render pass (see `Renderer::set_custom_draw`, and `examples/shader.rs`).

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere = "0.2"   # the renderer is re-exported as `glassmere::render`
```

```rust,ignore
use glassmere::{AppOptions, GpuSetup};

// `GpuSetup` runs for each window's renderer once it has been created; the
// callback is called for every Custom rectangle with id 7, with the scissor
// already set.
let options = AppOptions {
    gpu: Some(GpuSetup::new(|renderer| {
        renderer.set_custom_draw(7, Some(Box::new(|draw| {
            // draw.rect, draw.scale, draw.target_size, and wgpu's pass here
        })));
    })),
    ..AppOptions::default()
};
```

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-render-wgpu)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
