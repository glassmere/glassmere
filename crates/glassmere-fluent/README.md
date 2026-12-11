# glassmere-fluent

[![crates.io](https://img.shields.io/crates/v/glassmere-fluent)](https://crates.io/crates/glassmere-fluent) [![docs.rs](https://img.shields.io/docsrs/glassmere-fluent)](https://docs.rs/glassmere-fluent) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

Fluent message catalogs for Glassmere's `Ui::tr` and the compile-time checked `tr!` macro. Plurals, gender and arguments are the catalog's business; the framework's own controls (month and weekday names, window buttons, the grid and property menus) are looked up in the same catalogs under `glassmere-*` keys. English texts for them are built in, and this crate adds Czech and German.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere = { version = "0.2", features = ["fluent"] }   # `derive`, for `tr!`, is on by default
```

```rust,ignore
use glassmere::fluent::FluentMessages;

let mut messages = FluentMessages::new("cs-CZ", "en")?; // tries cs-CZ, cs, then en
messages.load_dir("locales")?;                         // locales/cs.ftl, locales/en/*.ftl, ...
effects.set_messages(Some(Box::new(messages)));        // in `update` or `init`

ui.label(tr!(ui, "files", count = 3));                 // with `messages = "locales/en.ftl"` under [package.metadata.glassmere]
                                                       // in Cargo.toml, checked against that file at build time
```

For numbers and dates, turn on the `icu` feature of `glassmere` ([`glassmere-icu`](https://crates.io/crates/glassmere-icu)).

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-fluent)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
