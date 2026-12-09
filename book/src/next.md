# Where to go next

You have seen the whole loop: state, messages, `update`, `view`, effects, themes, tests. What is left is mostly breadth.

## Flagship examples

| Run | To see |
| --- | --- |
| `cargo run -p glassmere-examples --example ide` | A mini IDE: file tree, tabs, a highlighted code editor with find and diagnostics. Press F12 for the inspector. |
| `cargo run -p glassmere-examples --example dashboard` | A 12,000-row data grid, a live event list fed by a worker thread, tiles that follow the grid and the stream. |
| `cargo run -p glassmere-examples --example shader` | A WGSL shader drawn inside a window beside ordinary controls. |
| `cargo run -p glassmere-examples --example application` | A 50,000-row list and grid, a tree, commands, drag and drop, two windows. |

## Reference

- [Architecture](https://github.com/glassmere/glassmere/blob/main/docs/architecture.md): how a frame works, and what a change invalidates.
- [Widgets](https://github.com/glassmere/glassmere/blob/main/docs/widgets.md): every built-in control, and writing your own.
- [State](https://github.com/glassmere/glassmere/blob/main/docs/state.md): threads, docking layouts, the optional reactive store.
- [Platform](https://github.com/glassmere/glassmere/blob/main/docs/platform.md): windows, graphics backends, input, native services.
- [Performance](https://github.com/glassmere/glassmere/blob/main/docs/performance.md) and [profiling](https://github.com/glassmere/glassmere/blob/main/docs/profiling.md).
- [Migrating from 0.1](https://github.com/glassmere/glassmere/blob/main/MIGRATION.md): every breaking change in 0.2, and the fix for each.
- [Known limitations](https://github.com/glassmere/glassmere/blob/main/docs/limitations.md): what does not work yet. Read it before you commit to a platform.
- API reference on [docs.rs](https://docs.rs/glassmere).

## Coming from another toolkit?

[From the web](https://github.com/glassmere/glassmere/blob/main/docs/from-the-web.md) maps the CSS and DOM you know onto Glassmere.

## Help, and helping

Questions go in an issue made with the Question form, and showcase posts in one made with the Showcase form. If you build something, add it to the [showcase](https://github.com/glassmere/glassmere/blob/main/SHOWCASE.md). If you hit a rough edge, there is a curated list of small, self-contained issues marked `good first issue`, and [CONTRIBUTING](https://github.com/glassmere/glassmere/blob/main/CONTRIBUTING.md) explains the branching model.
