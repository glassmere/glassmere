# glassmere-testing

[![crates.io](https://img.shields.io/crates/v/glassmere-testing)](https://crates.io/crates/glassmere-testing) [![docs.rs](https://img.shields.io/docsrs/glassmere-testing)](https://docs.rs/glassmere-testing) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

A headless harness, semantic finders and text snapshots for Glassmere UI tests. It runs your `App` on a real framework context with synthetic text metrics, so there is no window, GPU or font file, and input goes through the same paths as on a desktop. Each helper is one batch: `update` on its messages, then at most one `view`.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere-testing = "0.2"
```

```toml
[dev-dependencies]
glassmere-testing = "0.2"
```

```rust,ignore
use glassmere::{Key, Size};
use glassmere_testing::{assert_snapshot, Harness};

#[test]
fn adding_a_task() {
    let mut ui = Harness::app(Size::new(400.0, 300.0), Tasks::default());

    // Finders go by the label a screen reader would announce.
    let field = ui.by_label("New task");
    ui.focus(field);
    ui.type_text("Write the guide");
    ui.press(Key::Enter);

    assert_eq!(ui.state().tasks.len(), 1);

    // Deterministic text views of the tree, layout, accessibility and scene.
    assert_snapshot("tests/snapshots", "after-add", &ui.snapshot_tree());
}
```

`UPDATE_SNAPSHOTS=1 cargo test` rewrites snapshots after an intended change. The [testing chapter](https://github.com/glassmere/glassmere/blob/main/book/src/testing.md) of the guide has a complete, compiled example.

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-testing)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
