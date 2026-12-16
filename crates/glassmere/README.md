# glassmere

[![crates.io](https://img.shields.io/crates/v/glassmere)](https://crates.io/crates/glassmere) [![docs.rs](https://img.shields.io/docsrs/glassmere)](https://docs.rs/glassmere) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

The Glassmere facade, and the only crate most applications depend on. It re-exports the kernel (`glassmere-core`), the scene types, the CPU renderer and the inspector, and, behind features, the desktop host and GPU renderer, syntax highlighting, images, Fluent localization, the derive macros, ICU formatting, markup and the embedded renderer. Tests use the separate `glassmere-testing` crate.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere = "0.2"
```

```rust,no_run
use glassmere::{run, App, AppOptions, Button, Effects, Ui};

#[derive(Clone)]
enum Msg {
    Increase,
}

struct Counter {
    count: u32,
}

impl App for Counter {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Increase => self.count += 1,
        }
    }

    // Plain calls, every frame. The framework matches them to a retained
    // tree, so focus, scroll and animations survive and only changes repaint.
    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.label(format!("Count: {}", self.count));
        ui.button(Button::new("Increase").on_click(Msg::Increase));
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run(AppOptions::default(), Counter { count: 0 })?;
    Ok(())
}
```

In a debug build, press **F12** in the running window for the inspector.

Features: `desktop` (the winit host and the GPU renderer), `derive` and `images` are on by default. `desktop-cpu` in place of `desktop` is the host with the CPU renderer alone, for a much smaller program. `syntax` (highlighting for the code editor), `fluent` (message catalogs), `regex` (regular expressions in the code editor's find bar), `icu` (CLDR numbers and dates), `markup`, `platform` (file dialogs, notifications, tray, menus), `embedded`, `serde` and `diagnostics` are opt-in.

## More

- [The guide, from zero to a tested app](https://github.com/glassmere/glassmere/tree/main/book/src)
- [Examples](https://github.com/glassmere/glassmere/tree/main/examples)
- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).

The icons in `icons/` (`glassmere::icons`) are from [Lucide](https://lucide.dev), under the ISC License; see [`icons/LICENSE-Lucide.txt`](https://github.com/glassmere/glassmere/blob/main/crates/glassmere/icons/LICENSE-Lucide.txt).
