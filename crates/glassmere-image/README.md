# glassmere-image

[![crates.io](https://img.shields.io/crates/v/glassmere-image)](https://crates.io/crates/glassmere-image) [![docs.rs](https://img.shields.io/docsrs/glassmere-image)](https://docs.rs/glassmere-image) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

Image decoding for Glassmere: PNG, JPEG, WebP and GIF through the `image` crate, animated GIF, WebP and APNG, SVG through `resvg`, and a background loader so files never decode on the UI thread.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere-image = "0.2"
```

```rust,ignore
use glassmere_image::{decode, Loader};

// Decode bytes you already have...
let image = decode(&std::fs::read("logo.png")?)?;

// ...or load files off the UI thread. `done` wakes the UI loop.
let loader = Loader::new(|| { /* request a redraw */ });
loader.request("photo.jpg".into());
for (path, result) in loader.finished() {
    // result: Result<Image, ImageError>
}
```

Files are untrusted, so decoding is bounded: a file is at most 256 MiB, a raster image is at most 16384 pixels along a side and 256 MiB decoded (counted as at least 4 bytes a pixel), an SVG file is at most 16 MiB and 32 elements deep (an element counts a pattern, mask, clip path, filter, marker, `use` target or SVG image it uses as nested in it, and a style sheet is matched approximately, which can only count too much) and is rasterized within the same side and byte limits, and a file over a limit, or one a decoder panics on, is an `Err` while the loader goes on with the next file.

The facade exposes this as `glassmere::image` (feature `images`, on by default) and `Ui::image_file` for the common case.

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-image)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
