# glassmere-render-cpu

[![crates.io](https://img.shields.io/crates/v/glassmere-render-cpu)](https://crates.io/crates/glassmere-render-cpu) [![docs.rs](https://img.shields.io/docsrs/glassmere-render-cpu)](https://docs.rs/glassmere-render-cpu) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

A CPU renderer for Glassmere scenes: screenshots in any CI, image export, and the desktop host's renderer until a window needs the GPU, and on machines where no graphics adapter works. It follows the display list as the GPU renderer does (same clips, layers and shaped text, blending in linear light) and is close to the GPU's output, not identical: a comparison test holds the two to a stated tolerance, and is ignored by default because it needs a graphics adapter.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere-render-cpu = "0.2"
```

```rust,ignore
use glassmere_render_cpu::CpuRenderer;
use glassmere_scene::Color;

let mut renderer = CpuRenderer::new();
context.run(size, renderer.text_system(), view);
let pixels = renderer.render([800, 600], 1.0, context.scene(), Color::rgb(16, 23, 34));
```

In a desktop app, `GLASSMERE_RENDERER=cpu` forces it.

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-render-cpu)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
