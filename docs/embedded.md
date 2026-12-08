# Embedded

Glassmere runs on a microcontroller with a display and no operating system. The application is the same `App` with the same widgets; what changes is what is around it:

| On the desk | On a device |
| --- | --- |
| `glassmere` (winit, wgpu, cosmic-text) | `glassmere-core` without its `std` feature, and `glassmere-embedded` |
| A window and its event loop | The firmware's own loop and `EmbeddedUi` |
| System fonts, shaped text | Bitmap fonts built into the binary, on a character grid |
| A swapchain | A pixel buffer you send to the panel: all of it, a band at a time, or the rectangles that changed |

```toml
[dependencies]
glassmere-core = { version = "0.2.0", default-features = false }
glassmere-widgets = { version = "0.2.0", default-features = false }
glassmere-embedded = "0.2.0"
```

`glassmere-widgets` has the built-in widgets, such as `ui.progress(..)`, as methods of its `UiWidgets` trait; leave it out if the firmware draws only labels, buttons and widgets of its own. All three are `#![no_std]` with `alloc`, so the firmware needs a global allocator. CI runs `cargo check` for `thumbv7em-none-eabihf` on `glassmere-scene`, `glassmere-core` and `glassmere-widgets` without their `std` feature, `glassmere-embedded` and `examples/embedded-firmware`. The target must have atomics with compare-and-swap, because `glassmere-scene` holds its images in an `Arc`: `cargo check -p glassmere-core --no-default-features --target thumbv6m-none-eabi` fails.

## The loop

```rust
let mut ui = EmbeddedUi::new(Thermostat::default(), 320, 240);
let mut band = [Rgb565::default(); 320 * 24];
let mut pressed = false;
loop {
    // Input: a touch panel, keys, an encoder. Positions are f32 pixels.
    let touched = touch.read();
    match (touched, pressed) {
        (Some((x, y)), false) => ui.press(x, y),
        (Some((x, y)), true) => ui.drag(x, y),
        (None, true) => ui.release(),
        (None, false) => {}
    }
    pressed = touched.is_some();
    // Anything else the app should know is a message.
    if let Some(reading) = sensor.poll() {
        ui.send(Message::Measured(reading));
    }

    if ui.update(timer.now()) {
        for damage in ui.damage().to_vec() {
            // Paint `damage` a band at a time and send each band to the panel.
            let bottom = ((damage.y + damage.height) as i32 + 1).min(240);
            for y in (damage.y as i32..bottom).step_by(24) {
                // The last band is shorter when the panel ends inside it.
                let rows = 24.min(240 - y) as u32;
                let mut frame = Framebuffer::new(&mut band, 320, rows).at(0, y);
                ui.render(&mut frame);
                panel.send(0, y, &band[..320 * rows as usize]);
            }
        }
        ui.presented();
    }
    if !ui.animating() {
        sleep_until(ui.next_wake());
    }
}
```

`update` takes the time since start as a `Duration`, from a hardware timer or a tick count; animations, transitions and tooltips run on it. It runs `App::update` on what the input produced and declares the view only when something changed. `damage` is the rectangles that changed since `presented`, in pixels, at most eight (more become the whole screen), and the whole screen at first.

[`examples/embedded-firmware`](../examples/embedded-firmware) is a whole firmware crate with this loop behind a small `Board` trait, and `cargo run --example embedded` shows the same application on the desk, drawn by the embedded renderer into an RGB565 buffer.

## Memory

- **Frame buffer:** none is needed. A `Framebuffer` is any slice of pixels with a place on the screen (`at(x, y)`), and rendering into it paints what the scene has there, identical to that part of a full frame. 320 x 24 RGB565 pixels are 15 KiB; a whole 320 x 240 frame would be 150 KiB.
- **Pixel formats:** `Rgb565`, `Rgb888`, `Xrgb8888`, `Gray8` and `Mono`, or your own through the `Pixel` trait.
- **Fonts:** `FontSet::BUILTIN` is 6x13 and 9x18, regular and bold, about 35 KiB of flash, covering U+0020 to U+007E and U+00A0 to U+017F (Latin with diacritics), common punctuation, arrows, check marks and a few other symbols. `BitmapFont::new` takes your own, and `examples/bdf_convert.rs` in the crate converts BDF files.
- **Heap:** the tree, the layout and the scene live on the heap, in proportion to the number of widgets declared. `examples/embedded-firmware` gives its check build a 96 KiB heap that never frees, which only a check needs: handling input allocates again (measured on a 64-bit host, the thermostat did on every turn that handled input), so real firmware needs an allocator that frees, such as `embedded-alloc`. The firmware has not been run on a device.

## What is different

- Text is on a character grid, left to right, in the face whose cell height is nearest the style's font size. The style's `align`, `line_height` and `letter_spacing`, the font family and italic are ignored; a weight of 600 or more is bold. `EmbeddedMeasurer` and the renderer share their layout code, so text fits where it was measured.
- Colours blend as sRGB numbers, not in linear light, so anti-aliased edges are slightly darker than on the desktop renderers. Opaque areas are identical.
- A layer applies its opacity, and its transform when that is only a move; a transform with any scale, rotation or skew is ignored whole, its move included. Vector images and `Primitive::Custom` are skipped. `RenderOptions::shadows` turns shadows off.
- Without `std`, `glassmere-core` has no threads, files or channels: `Effects::spawn`, `choose_files`, watched files, `Ui::image_file` and `MessageSender` are absent, and so are `text_area` and `code_editor`, whose text storage needs `std`. A stylesheet is parsed from a string (`include_str!`) and may not use `background-image`. Messages from interrupts or other tasks reach the app through `EmbeddedUi::send` from the loop.
- There is no accessibility bridge and no clipboard on a device: `EmbeddedUi` does not read the app's `Effects::copy` or answer its `Effects::paste`.

Performance on real hardware has not been measured: the renderer is tested on a host for correctness against the CPU renderer, and only type-checked (`cargo check`), not linked or run, for `thumbv7em-none-eabihf`.
