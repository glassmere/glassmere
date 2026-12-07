# The inspector and hot restart

## The inspector

Press <kbd>F12</kbd> in a Glassmere window of a debug build. A second window opens, itself written in Glassmere, with tabs for:

- **Tree.** Every node with its key, kind, style and the dirty flags the latest declaration set on it. Pick one and the target window outlines it.
- **Accessibility.** The same node list as the Tree tab, showing each node's role, name, value and state (checked, selected, expanded, focused, disabled) as assistive technology sees them.
- **Events.** The input events that reached the window, each with the frame it came in and whether the window took it.
- **Frames.** Time per frame, split into declare, layout, paint and render.
- **GPU.** The adapter, per-pass GPU time where the adapter supports timestamps, draw calls and GPU memory.
- **Scene.** What the window holds on the CPU (nodes, scene primitives, paint caches, decoded images), and the offscreen layers of its last scene, each with its bounds, primitive count and opacity.
- **State.** If the view calls `Ui::observe` on the optional reactive `Store`, each signal and derived value with its version, what each derived value read, and which ones changed last.
- **Diagnostics.** In debug builds the framework warns about the mistakes that cost the most (`Context::set_diagnostics` turns the checks on in a release build): keys that change every frame (`UnstableIds`), layout that moves nothing for thirty frames in a row, a tree that repaints most of itself frame after frame, a container, other than a virtual list, tree or grid, with more than 500 direct children. Each entry shows the node it is about, where it has one, and how many times it was reported.

Setting the `GLASSMERE_INSPECT` environment variable, to any value, opens it at start. The inspector is on by default in a debug build, which is what `cargo run` makes, and off in a release build, so that an application does not ship it unasked. `AppOptions { devtools: true, .. }` keeps it in a release build, to read the frame times of one, and `devtools: false` leaves it out of a debug build. The model and views live in `glassmere-devtools`, which has no platform dependencies, so a host that is not winit can show the same inspector.

## Hot restart

`glassmere-dev` rebuilds your app when its sources change and restarts it **with its state**:

```sh
cargo install glassmere-dev
glassmere-dev                       # the package in this directory
glassmere-dev -- --my-flag          # arguments after `--` go to the app
```

A failed build leaves the running app alone. To keep state across a restart, implement `App::save_state`, which returns an `Option<String>`, and read it back with `glassmere::hot::saved_state()` when constructing the app:

```rust,ignore
fn save_state(&self) -> Option<String> {
    Some(self.count.to_string())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let count = glassmere::hot::saved_state().and_then(|s| s.parse().ok()).unwrap_or(0);
    run(AppOptions::default(), Counter { count })?;
    Ok(())
}
```

This is the edit-and-see loop, not persistence: an application saves its own files.

## Live stylesheets and markup

Two things reload without a rebuild at all: a stylesheet ([chapter 6](theming.md)) and a view written in the `.glass` markup language (`glassmere-markup`, the `markup` feature), previewed and edited visually with `glassmere-designer`. See [markup](https://github.com/glassmere/glassmere/blob/main/docs/markup.md).

Next: [localization](localization.md).
