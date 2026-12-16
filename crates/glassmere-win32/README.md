# glassmere-win32

[![crates.io](https://img.shields.io/crates/v/glassmere-win32)](https://crates.io/crates/glassmere-win32) [![docs.rs](https://img.shields.io/docsrs/glassmere-win32)](https://docs.rs/glassmere-win32) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

What Windows will only tell a window procedure. A window that draws its own title bar must answer `WM_NCHITTEST` with `HTMINBUTTON`, `HTMAXBUTTON` or `HTCLOSE` over its own caption buttons, or Windows 11 will not offer the snap layouts flyout over the maximize button. That message is sent, not posted, so only a subclassed window procedure can answer it. The crate also fills a window with its background colour as it opens, gives a frameless window the system's shadow, reads whether the user turned animations off or a contrast theme on and whether that theme is a light one, registers the name shown beside notifications, and, with the `menu` feature, attaches a native menu bar.

**This is the one crate in the Glassmere workspace whose library code uses `unsafe`.** It is confined to the two window procedures and the state one of them shares, the Win32 calls around it (subclassing and unsubclassing the window, extending the frame by a pixel for the shadow, reading the animation and contrast settings, converting a screen point to client pixels, writing that name to the registry) and, with `menu`, attaching the menu bar to a raw window handle and loading the two `uxtheme` functions that make its dropdowns dark. Every other library crate forbids `unsafe`. Elsewhere than Windows this crate is empty.


## Use it

```toml
[dependencies]
glassmere-win32 = "0.2"
```

You rarely depend on it by hand: `glassmere-winit` depends on it on Windows, and its `platform` feature turns on `menu`.

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-win32)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
