# Themes, tokens and stylesheets

Colours are not written into widgets. They are *tokens*: `surface`, `text`, `accent`, `control`, `focus` and a dozen more, held by a `Theme`. Two themes are built in, `Theme::dark()` and `Theme::light()`, and the window follows the operating system's choice until you say otherwise.

```rust,ignore
{{#include ../snippets/examples/tasks_theme.rs:view}}
```

## Tokens

`ui.theme().surface` is the token of the theme in force *this frame*. Use it for surfaces you draw yourself, and they follow a switch between dark and light for free. A colour written as `Color::rgb(24, 35, 49)` does not, which is why the built-in widgets never use one.

`effects.set_theme(Theme::light())` changes the theme at run time. `AppOptions::theme` chooses the start: `ThemeChoice::System` follows the OS, `ThemeChoice::Fixed(theme)` pins it.

## Stylesheets

A stylesheet names styles so they can live in a file, and it reloads while the app runs:

```text
{{#include ../snippets/examples/tasks.style}}
```

`AppOptions::stylesheet` points at the file. Save it with the window open and the app changes within a tenth of a second; a sheet with a mistake is reported and the last good one stays. In code, `ui.class("primary")` returns the style, and `style_sheet!("tasks.style")` parses a file at compile time so that an unknown property is a build error naming the line.

`token accent #1a9c8f` overlays whichever theme is active, so the user's choice of dark or light is kept and your accent colour is too. That is the usual way to brand an app: change a handful of tokens, not every widget.

Try it:

```sh
cargo run -p glassmere-book --example tasks_theme
```

Then edit `book/snippets/examples/tasks.style` while it runs.

Next: [testing without a window](testing.md).
