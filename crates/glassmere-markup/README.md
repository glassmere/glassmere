# glassmere-markup

[![crates.io](https://img.shields.io/crates/v/glassmere-markup)](https://crates.io/crates/glassmere-markup) [![docs.rs](https://img.shields.io/docsrs/glassmere-markup)](https://docs.rs/glassmere-markup) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

A small markup language for Glassmere views, read while the app runs, so a view can be edited and seen without a rebuild. Elements map to widgets; `bind`, `if` and `for` connect them to values; a `data` block supplies preview values. `glassmere-designer` previews and edits these files visually.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere = { version = "0.2", features = ["markup"] }
```

```text
// counter.glass
data { count: 3 }

column { padding: 24; gap: 12
    label "Clicked {count} times"
    row { gap: 8
        button "Decrease" { on-click: decrease; enabled: count > 0 }
        button "Increase" { on-click: increase }
    }
}
```

```rust,ignore
use glassmere::markup::{LiveMarkup, MarkupEvent, Values};

// `self.view` is `LiveMarkup::new("counter.glass")`, and `self.values` the values the file reads;
// the view reloads whenever the file changes on disk.
fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
    self.view.show(ui, &self.values, |event| event);
}
```

See `examples/markup.rs` and `docs/markup.md`.

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-markup)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
