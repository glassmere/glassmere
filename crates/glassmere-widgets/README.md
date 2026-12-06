# glassmere-widgets

[![crates.io](https://img.shields.io/crates/v/glassmere-widgets)](https://crates.io/crates/glassmere-widgets) [![docs.rs](https://img.shields.io/docsrs/glassmere-widgets)](https://docs.rs/glassmere-widgets) ![License](https://img.shields.io/badge/license-Apache--2.0-blue)

The built-in widgets of [Glassmere](https://github.com/glassmere/glassmere): switches, radio buttons, progress bars, spinners, collapsible sections and more, declared as methods on `Ui` through the `UiWidgets` trait. Like the kernel, it builds without `std` when `default-features = false`.

Most applications should depend on [`glassmere`](https://crates.io/crates/glassmere), which re-exports this crate. Depend on `glassmere-widgets` directly beside `glassmere-core`, for firmware or a host of your own.

## Use it

```toml
[dependencies]
glassmere-core = "0.2"
glassmere-widgets = "0.2"
```

```rust,ignore
use glassmere_core::Ui;
use glassmere_widgets::UiWidgets;

fn view(ui: &mut Ui<'_, Msg>, state: &State) {
    ui.switch("Wi-Fi", state.wifi, Msg::Wifi);
    ui.progress("Download", Some(state.done));
}
```

The widgets are built on `glassmere-core`'s hidden `kernel` module, which is not a stable interface: use the version of this crate that matches `glassmere-core`.

## License

Apache-2.0.
