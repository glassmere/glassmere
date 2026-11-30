# Introduction

Glassmere is a native GUI framework for Rust with one unusual idea: you write the view the way you would in an immediate-mode library, and you get the guarantees of a retained one.

```rust,ignore
fn view(&self, ui: &mut Ui<'_, Msg>) {
    ui.label(format!("Count: {}", self.count));
    ui.button(Button::new("Increase").on_click(Msg::Increase));
}
```

That function is plain Rust. It runs after every batch of input, reads `&self`, and declares what the window should look like *now*. There is no widget tree for you to build, hold or patch.

Underneath, the framework keeps a retained tree. Each call in `view` is matched against it, so a widget that is declared again is the same widget as before: it keeps its focus, its scroll offset, its text selection and undo history, and its running animation. Only what changed is laid out, painted and sent to the GPU.

| You write | The framework keeps |
| --- | --- |
| `view`, a function of your state, every time | Widget identity, so focus, scroll, selection and animations survive |
| State in plain structs and enums | Layout and paint caches, so unchanged parts cost nothing |
| Messages and an `update` function (the Elm architecture) | Accessibility tree, hit testing, damage rectangles |

## What you get without adding a crate

Glassmere is meant to be complete out of the box:

- **An inspector.** Press <kbd>F12</kbd> in any app: the node tree, styles, accessibility, events, frame and GPU timings, and warnings such as unstable keys. (`glassmere-devtools`; [chapter 9](tooling.md))
- **Tests without a window.** A headless harness with finders by accessible label, real input paths and text snapshots. (`glassmere-testing`; [chapter 8](testing.md))
- **Localization.** Fluent catalogs with compile-checked keys, and CLDR numbers and dates behind a feature. (`glassmere-fluent`, `glassmere-icu`; [chapter 10](localization.md))
- **Your own GPU drawing.** A rectangle of the window can be yours to fill with wgpu. (`examples/shader.rs`)
- **A code editor, data grid, docking, rich text, themes, animation and accessibility.**

## How this guide works

The guide builds one small application, a task list, a chapter at a time. Every program in it is a real file under [`book/snippets`](https://github.com/glassmere/glassmere/tree/main/book/snippets) that the workspace builds and tests, so the code you read is code that compiles against the version of the framework you are reading about. Run any chapter's program from a checkout with:

```sh
cargo run -p glassmere-book --example tasks_layout
```

You need Rust 1.92 or newer. On Linux, the usual windowing packages (X11 or Wayland, and xkbcommon) are required.

Ready? [Let's open a window.](first-app.md)
