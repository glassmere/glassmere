# The inspector and hot restart

## The inspector

Press <kbd>F12</kbd> in any Glassmere window. A second window opens, itself written in Glassmere, with tabs for:

- **Tree.** Every node with its key, kind, style and the dirty flags the latest declaration set on it. Pick one and the target window outlines it.
- **Accessibility.** The tree assistive technology sees: roles, names, values and actions.
- **Events.** What input reached the window, and what it turned into.
- **Frames.** Time per frame, split into declare, layout, paint and render.
- **GPU.** The adapter, per-pass GPU time where the adapter supports timestamps, draw calls and GPU memory.
- **Scene.** The paint commands of the last frame, and the offscreen layers they made.
- **State.** If you use the optional signal `Store`, what each derived value read and which one moved last.
- **Diagnostics.** In debug builds the framework warns about the mistakes that cost the most (`Context::set_diagnostics` turns the checks on in a release build): keys that change every frame (`UnstableIds`), layout that moves nothing for thirty frames in a row, a tree that repaints most of itself frame after frame, a container with hundreds of direct children. Each says which node, and how often.

Setting `GLASSMERE_INSPECT=1` opens it at start, and `AppOptions { devtools: false, .. }` turns it off for a release build. The model and views live in `glassmere-devtools`, which has no platform dependencies, so a host that is not winit can show the same inspector.

## Hot restart

`glassmere-dev` rebuilds your app when its sources change and restarts it **with its state**:

```sh
cargo install glassmere-dev
glassmere-dev                       # the package in this directory
glassmere-dev -- --my-flag          # arguments after `--` go to the app
```

A failed build leaves the running app alone. To keep state across a restart, implement `App::save_state`, which returns a string, and read it back with `glassmere::hot::saved_state()` when constructing the app:

```rust,ignore
fn save_state(&self) -> Option<String> {
    Some(self.count.to_string())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let count = glassmere::hot::saved_state().and_then(|s| s.parse().ok()).unwrap_or(0);
    run(AppOptions::default(), Counter { count })
}
```

This is the edit-and-see loop, not persistence: an application saves its own files.

## Live stylesheets and markup

Two things reload without a rebuild at all: a stylesheet ([chapter 7](theming.md)) and a view written in the `.glass` markup language (`glassmere-markup`), previewed and edited visually with `glassmere-designer`. See [markup](https://github.com/glassmere/glassmere/blob/main/docs/markup.md).

Next: [localization](localization.md).
