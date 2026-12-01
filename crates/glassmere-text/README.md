# glassmere-text

[![crates.io](https://img.shields.io/crates/v/glassmere-text)](https://crates.io/crates/glassmere-text) [![docs.rs](https://img.shields.io/docsrs/glassmere-text)](https://docs.rs/glassmere-text) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

Font loading, shaping and measuring on cosmic-text, shared by the GPU and CPU renderers so that layout and pixels agree whichever one draws. Shaped buffers are kept between frames.

A renderer of your own should shape with the same `TextSystem` the framework measured with; otherwise text will not match its layout.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere-text = "0.2"
```

```rust,ignore
use glassmere_text::TextSystem;

// One text system per renderer; it implements the measuring trait the
// kernel lays text out with.
let mut text = TextSystem::default(); // or TextSystem::with_fonts([bytes, ..]): exactly these fonts, no system fonts
```

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-text)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
