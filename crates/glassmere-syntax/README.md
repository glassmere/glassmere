# glassmere-syntax

[![crates.io](https://img.shields.io/crates/v/glassmere-syntax)](https://crates.io/crates/glassmere-syntax) [![docs.rs](https://img.shields.io/docsrs/glassmere-syntax)](https://docs.rs/glassmere-syntax) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

Syntax highlighting for Glassmere's code editor, through syntect's bundled Sublime Text grammars and themes. A highlighter keeps parser state at checkpoints every 32 lines, so after an edit it parses again from the nearest checkpoint before the edit, and only as far as the lines being drawn.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere = "0.2"   # the `syntax` feature is on by default
```

```rust,ignore
use glassmere::syntax::SyntectHighlighter;
use glassmere::{CodeEditorOptions, TextDocument};

// One highlighter per theme: the view reads the one that fits the window.
let highlighter = std::cell::RefCell::new(SyntectHighlighter::new("rs", true)); // language, dark

ui.code_editor(
    &document, // a TextDocument over a rope
    CodeEditorOptions {
        label: "Rust source".into(),
        highlighter: Some(&highlighter),
        ..CodeEditorOptions::default()
    },
    Msg::Edit, // each edit, caret move or find change arrives as a TextOp
);
```

See `examples/editor.rs` and the mini-IDE, `examples/ide.rs`, for the whole thing with find, diagnostics and multiple files.

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-syntax)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
