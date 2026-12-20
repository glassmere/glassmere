# Themes, tokens and stylesheets

Colours are not written into widgets. They are *tokens*, held by a `Theme`: 26 of them, among them `surface`, `text`, `accent`, `control` and `focus`. Two themes are built in, `Theme::dark()` and `Theme::light()`, and the window follows the operating system's choice until you say otherwise. A third, `Theme::high_contrast()`, and its light twin, `Theme::high_contrast_light()`, take the place of either while the system's high-contrast setting is on.

```rust,ignore
{{#include ../snippets/examples/tasks_theme.rs:view}}
```

## Tokens

`ui.theme().surface` is the token of the theme in force *this frame*. Use it for surfaces you draw yourself, and they follow a switch between dark and light for free. A colour written as `Color::rgb(24, 35, 49)` stays what it is when the theme changes.

`effects.set_theme(Theme::light())` changes the theme at run time. `AppOptions::theme` chooses what the window starts with and follows: `ThemeChoice::System` is the OS's light or dark preference, applied again when the OS switches, and `ThemeChoice::Fixed(theme)` is that theme whatever the OS prefers about light or dark.

While the system asks for high contrast (a Windows contrast theme, GNOME's high-contrast setting), the host shows `Theme::high_contrast()`, or `Theme::high_contrast_light()` for a light contrast theme, with a border round controls, your stylesheet's tokens on top. `effects.set_theme` does nothing then, and the window's own theme comes back when the setting ends. An app with a high-contrast look of its own calls `follow_system_high_contrast(false)` before `run`, or sets `GLASSMERE_SYSTEM_CONTRAST=off`.

## Stylesheets

A stylesheet names styles so they can live in a file, and it reloads while the app runs:

```text
{{#include ../snippets/examples/tasks.style}}
```

`AppOptions::stylesheet` points at the file while you develop. The host looks at it every 100 ms (every 500 ms once two minutes have passed with no change), and reads a changed file once it has stopped changing, so a save shows in the window within a fraction of a second. A reload with a mistake in the sheet is reported on stderr and the last good sheet stays; a mistake in the sheet at start ends `run` with an error. In code, `ui.class("primary")` returns the style, and `style_sheet!("assets/app.style")` (a path relative to the crate's manifest) parses the file while the crate compiles, so that an unknown property is a build error naming the line.

`token accent #1a9c8f` overlays whichever theme is active, so the user's choice of dark or light is kept and your accent colour is too. That is one way to brand an app: change a handful of tokens, not every widget. To tint one widget instead, give its style an `accent_color` (`accent-color` in a sheet): the check box, radio button, switch, slider, progress bar or selected-row bar then takes that colour in place of the theme's `accent`.

A path made with `env!("CARGO_MANIFEST_DIR")` is a place on the machine that built the program, so a copy of the binary on another machine has no file there. `AppOptions::stylesheet_text` is the same sheet compiled in with `include_str!`. It is installed when the path is not set or its file is missing, and a file that exists wins, so the path is for development and the text is what ships:

```rust,ignore
{{#include ../snippets/examples/tasks_theme.rs:options}}
```

A mistake in the compiled-in text ends `run` with an error, as one in the file does. A path whose file is missing is not looked at again once the text has taken its place.

Try it:

```sh
cargo run -p glassmere-book --example tasks_theme
```

Then edit `book/snippets/examples/tasks.style` while it runs.

Next: [testing without a window](testing.md).
