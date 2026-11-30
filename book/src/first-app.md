# Zero to a window

Create a project and add Glassmere:

```sh
cargo new hello-glassmere
cd hello-glassmere
cargo add glassmere
```

Or start from the template, which also sets up a test and the hot-restart runner:

```sh
cargo generate --git https://github.com/glassmere/glassmere templates/app --name hello-glassmere
```

Replace `src/main.rs` with the whole program:

```rust,ignore
{{#include ../snippets/examples/first_app.rs:all}}
```

`cargo run` opens a window with a label and a button. Click the button and the number goes up. Press <kbd>F12</kbd> and an inspector window opens beside it.

## The three parts

An application is a type that implements `App`, and an `App` is three things.

**State.** Whatever you like, in your own type:

```rust,ignore
{{#include ../snippets/examples/first_app.rs:state}}
```

**Messages.** The things that can happen, as a `Clone` enum. A widget is declared together with the message it sends:

```rust,ignore
{{#include ../snippets/examples/first_app.rs:message}}
```

**`update`** is the only place state changes:

```rust,ignore
{{#include ../snippets/examples/first_app.rs:update}}
```

**`view`** is the declaration. It reads `&self`, so it cannot change state; it can only say what should be on screen:

```rust,ignore
{{#include ../snippets/examples/first_app.rs:view}}
```

## What happens when you click

1. The click lands on the button node, and the framework queues it against that node.
2. At the end of the batch, the node's handler turns it into `Msg::Increase`.
3. `update` runs with that message, then `view` runs **once**, and sees the new count.
4. The framework matches the declaration to the retained tree, finds the label's text changed, re-measures and repaints that one label, and presents the damaged rectangle.

The view never runs in response to itself, and it never sees state that is half-updated. A batch of ten clicks is ten calls to `update` and one call to `view`.

Next: [state, messages and identity](state.md).
