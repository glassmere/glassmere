# glassmere-derive

[![crates.io](https://img.shields.io/crates/v/glassmere-derive)](https://crates.io/crates/glassmere-derive) [![docs.rs](https://img.shields.io/docsrs/glassmere-derive)](https://docs.rs/glassmere-derive) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

Procedural macros for Glassmere: `#[derive(Properties)]` turns a struct into property grid rows (an editor per field type, with groups, ranges, choices and nested structs), `#[derive(PropertyChoice)]` edits an enum as a drop-down, `tr!` checks a localization key and its arguments at compile time against the catalog named under `[package.metadata.glassmere]` in the using crate's manifest, and `style_sheet!` parses a stylesheet while the crate compiles.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere = "0.2"   # re-exported; `derive` is on by default
```

```rust,ignore
use glassmere::{Color, Properties};

#[derive(Properties)]
struct Card {
    #[property(group = "Content")]
    title: String,
    #[property(group = "Layout", min = 80.0, max = 420.0, step = 10.0, suffix = " px")]
    width: f64,
    #[property(group = "Appearance")]
    fill: Color,
    #[property(readonly)]
    revision: u32,
}
```

See `examples/properties.rs`.

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-derive)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
