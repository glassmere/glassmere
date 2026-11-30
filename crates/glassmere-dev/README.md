# glassmere-dev

[![crates.io](https://img.shields.io/crates/v/glassmere-dev)](https://crates.io/crates/glassmere-dev) [![docs.rs](https://img.shields.io/docsrs/glassmere-dev)](https://docs.rs/glassmere-dev) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

The development runner: it builds your Glassmere app, runs it, and when a watched source file changes rebuilds it and restarts it **with its state**. A failed build leaves the running app alone.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```sh
cargo install glassmere-dev
```

```sh
glassmere-dev                              # the package in this directory
glassmere-dev --example counter            # cargo build arguments are passed through
glassmere-dev --watch assets -- --my-flag  # extra watched paths; arguments after `--` go to the app
```

To keep state across a restart, implement `App::save_state` (return a string) and read it back with `glassmere::hot::saved_state()` when constructing the app. This is for the edit-and-see loop, not for saving documents.

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-dev)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
