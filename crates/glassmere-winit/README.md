# glassmere-winit

[![crates.io](https://img.shields.io/crates/v/glassmere-winit)](https://crates.io/crates/glassmere-winit) [![docs.rs](https://img.shields.io/docsrs/glassmere-winit)](https://docs.rs/glassmere-winit) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

The event-driven desktop host: windows and logical coordinates, a wgpu surface (with the CPU renderer as a fallback), keyboard, pointer, touch and IME translation, AccessKit, clipboard, multiple windows sharing one device, and the F12 inspector window.

`glassmere::run` is this crate's loop. Depend on it directly only to replace the facade's defaults.

The `gpu` feature, on by default, is the wgpu renderer. Without it there is no wgpu in the build and the CPU renderer paints every window; `glassmere`'s `desktop-cpu` feature asks for that.

Part of [Glassmere](https://github.com/glassmere/glassmere), a native GUI framework for Rust. You write the view as plain function calls every frame, Elm-style (`update` and `view`); underneath, a retained tree keeps widget identity, layout and paint between frames and only redoes what changed.

## Use it

```toml
[dependencies]
glassmere-winit = "0.2"
```

```rust,no_run
use glassmere_winit::{run, AppOptions};
# use glassmere_core::{App, Effects, Ui};
# struct MyApp;
# impl App for MyApp {
#     type Message = ();
#     fn update(&mut self, _: (), _: &mut Effects<'_, ()>) {}
#     fn view(&self, _: &mut Ui<'_, ()>) {}
# }

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run(AppOptions::default(), MyApp)?;
    Ok(())
}
```

## More

- [Glassmere on GitHub](https://github.com/glassmere/glassmere)
- [API documentation](https://docs.rs/glassmere-winit)
- [The guide](https://github.com/glassmere/glassmere/tree/main/book/src)

## License

[Apache License, Version 2.0](https://github.com/glassmere/glassmere/blob/main/LICENSE).
