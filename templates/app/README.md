# {{project-name}}

{{description}}

```sh
cargo run
```

| Press | To get |
| --- | --- |
| <kbd>F12</kbd> | The inspector: node tree, styles, accessibility, events, frame and GPU timings, diagnostics. It is there in a debug build, which is what `cargo run` makes, and not in a release build unless `main` sets `devtools: true`. |

## Edit and see

```sh
cargo install glassmere-dev
glassmere-dev
```

`glassmere-dev` rebuilds the app when its sources change and restarts it with its state, which `Notes::save_state` hands over and `glassmere::hot::saved_state` reads back in `main`. A build that fails leaves the running app alone.

`assets/app.style` reloads without a rebuild: change `token accent` and save.

## Test

```sh
cargo test
```

`tests/ui.rs` runs the app headlessly. Add `assert_snapshot` calls over `ui.snapshot_tree()` to see changes to the tree in review; `ui.snapshot_layout()` adds the bounds and `ui.snapshot_accessibility()` shows what assistive technology sees.

## Next

- [The Glassmere guide](https://github.com/glassmere/glassmere/tree/main/book/src)
- [API reference](https://docs.rs/glassmere)
