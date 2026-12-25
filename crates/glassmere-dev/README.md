# glassmere-dev

[![crates.io](https://img.shields.io/crates/v/glassmere-dev)](https://crates.io/crates/glassmere-dev) [![docs.rs](https://img.shields.io/docsrs/glassmere-dev)](https://docs.rs/glassmere-dev) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

The development runner: it builds your Glassmere app with `cargo build`, runs it, and when a watched `.rs` or `.toml` file changes rebuilds it and restarts it **with its state**. A failed build leaves the running app alone. On Windows it runs a copy named `<name>-hot.exe`, so an app that sets no `AppOptions::app_id`, which is then the executable's name, has another id under the runner than in a normal run, and another remembered window place.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```sh
cargo install glassmere-dev
```

```sh
glassmere-dev                                    # watches the current directory
glassmere-dev --example counter                  # other arguments go to `cargo build`
glassmere-dev --watch src --watch ../shared -- --my-flag
# --watch names what is watched instead of the current directory (only .rs and .toml
# files count); arguments after `--` go to the app. --poll MS sets how often the
# files are looked at (500 by default, 50 at least).
```

To keep state across a restart, implement `App::save_state` (return `Some` string) and read it back with `glassmere::hot::saved_state()` when constructing the app. This is for the edit-and-see loop, not for saving documents.

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-dev)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
