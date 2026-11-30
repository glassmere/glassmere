# glassmere-win32

[![crates.io](https://img.shields.io/crates/v/glassmere-win32)](https://crates.io/crates/glassmere-win32) [![docs.rs](https://img.shields.io/docsrs/glassmere-win32)](https://docs.rs/glassmere-win32) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

What Windows will only tell a window procedure. A window that draws its own title bar must answer `WM_NCHITTEST` with `HTMAXBUTTON` over its maximize button, or Windows 11 will not offer the snap layouts flyout. That message is sent, not posted, so only a subclassed window procedure can answer it. With the `menu` feature it also attaches a native menu bar.

**This is the one crate in the Glassmere workspace that contains `unsafe` code**, and it is all of it: one window procedure, a shared rectangle it reads, and (with `menu`) the calls that take a raw window handle. Every other crate forbids `unsafe`. Elsewhere than Windows this crate is empty.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere-win32 = "0.2"
```

You rarely depend on it by hand: `glassmere-winit` enables it on Windows when a window draws its own title bar.

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-win32)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
