# Themes, tokens and stylesheets

Colours are not written into widgets. They are *tokens*, held by a `Theme`: 21 of them, among them `surface`, `text`, `accent`, `control` and `focus`. Two themes are built in, `Theme::dark()` and `Theme::light()`, and the window follows the operating system's choice until you say otherwise.

```rust,ignore
{{#include ../snippets/examples/tasks_theme.rs:view}}
```

## Tokens

`ui.theme().surface` is the token of the theme in force *this frame*. Use it for surfaces you draw yourself, and they follow a switch between dark and light for free. A colour written as `Color::rgb(24, 35, 49)` stays what it is when the theme changes.

`effects.set_theme(Theme::light())` changes the theme at run time. `AppOptions::theme` chooses what the window starts with and follows: `ThemeChoice::System` is the OS's light or dark preference, applied again when the OS switches, and `ThemeChoice::Fixed(theme)` is that theme whatever the OS prefers.

## Stylesheets

A stylesheet names styles so they can live in a file, and it reloads while the app runs:

```text
{{#include ../snippets/examples/tasks.style}}
```

`AppOptions::stylesheet` points at the file. The host looks at it every 100 ms (every 500 ms once two minutes have passed with no change), and reads a changed file once it has stopped changing, so a save shows in the window within a fraction of a second. A reload with a mistake in the sheet is reported on stderr and the last good sheet stays; a mistake in the sheet at start ends `run` with an error. In code, `ui.class("primary")` returns the style, and `style_sheet!("assets/app.style")` (a path relative to the crate's manifest) parses the file while the crate compiles, so that an unknown property is a build error naming the line.

`token accent #1a9c8f` overlays whichever theme is active, so the user's choice of dark or light is kept and your accent colour is too. That is one way to brand an app: change a handful of tokens, not every widget.

Try it:

```sh
cargo run -p glassmere-book --example tasks_theme
```

Then edit `book/snippets/examples/tasks.style` while it runs.

Next: [testing without a window](testing.md).
