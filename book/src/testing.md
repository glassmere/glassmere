# Testing without a window

`glassmere-testing` runs your `App` on a real framework context, with synthetic text metrics, and no window, GPU or font files. Input goes through the same paths as on a desktop: a click is a pointer press and release against the node under it, a key goes to the focused widget. Each helper is one batch, so `update` runs on its messages and the view runs at most once.

Add it as a dev-dependency:

```toml
[dev-dependencies]
glassmere-testing = "0.2"
```

Here is the app under test, a stripped-down task list:

```rust,ignore
{{#include ../snippets/tests/tasks.rs:app}}
```

## Drive it like a user

```rust,ignore
{{#include ../snippets/tests/tasks.rs:behaviour}}
```

Finders go by **accessible label**: `by_label("New task")` finds what a screen reader would announce with that name. That keeps tests honest about accessibility (a widget nobody can name is a widget a test can't find), and it keeps them independent of the layout. `find(&["page", "list", "row"])` addresses by explicit key path when you need that, and the failure message lists the keys that *were* there.

`harness.state()` is your `App`, so assertions read plain fields.

## Snapshots

Four views of the tree are available as text: `snapshot_tree` (kinds, roles, labels), `snapshot_layout` (plus bounds), `snapshot_accessibility` (what assistive technology sees) and `snapshot_scene` (the paint commands).

```rust,ignore
{{#include ../snippets/tests/tasks.rs:snapshot}}
```

The text is deterministic, so a diff in review shows exactly what moved. The tree for the empty list above is:

```text
{{#include ../snippets/tests/snapshots/tasks-tree.snap}}
```

The first run writes the file and fails so that you read it; `UPDATE_SNAPSHOTS=1 cargo test` rewrites after an intended change.

## What this does not do

It does not paint pixels. For that, the CPU renderer (`glassmere-render-cpu`) renders a scene to an image in any CI, and the framework's own tests compare it with the GPU renderer's output. See [renderers](https://github.com/glassmere/glassmere/blob/main/docs/renderers.md).

Next: [the inspector and hot restart](tooling.md).
