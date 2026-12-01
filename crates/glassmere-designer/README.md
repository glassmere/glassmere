# glassmere-designer

[![crates.io](https://img.shields.io/crates/v/glassmere-designer)](https://crates.io/crates/glassmere-designer) [![docs.rs](https://img.shields.io/docsrs/glassmere-designer)](https://docs.rs/glassmere-designer) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

A window that shows a Glassmere markup file as you edit it, and edits it: pick an element in the outline, or with the Pick element button and a click in the preview, change its text, class and properties on the right, and every change is written back to the file. Saving the file in any other editor updates the preview too.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```sh
cargo install glassmere-designer
```

```sh
glassmere-designer view.glass
```

The preview uses the file's `data` block for its values. A file that does not exist is created with a small starting view.

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-designer)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
