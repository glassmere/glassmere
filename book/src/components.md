# Components and functions

The view for a screen gets long. There are three ways to split it, and the first one that fits is the right one.

## A function

Most reuse is a function that declares built-in widgets. It has no trait, no registration and no state of its own:

```rust,ignore
{{#include ../snippets/examples/tasks_component.rs:parent}}
```

`task_row` is the whole story. Because its row is declared inside `ui.keyed(..)`, each row has an identity of its own, named after the task. (`#[track_caller]` tells apart the widgets that a function declares directly, outside any closure, by where the function is called; here the row is named, so this function does not depend on it.)

## A component

When the piece has **state and messages of its own**, make it a struct. `Component` has the same two required methods as `App`, `update` and `view`:

```rust,ignore
{{#include ../snippets/examples/tasks_component.rs:component}}
```

The component owns its draft, so the application never handles typing itself: it only forwards the component's messages. The parent places it with `ui.component(style, &self.composer, Msg::Composer)`, which gives it a stable scope and wraps its messages into the parent's. In `update`, the parent forwards the ones it does not care about with `self.composer.update(message, &mut effects.map(Msg::Composer))`, and reacts to the ones it does: only the application knows what a task is, so it takes the draft when the component says `Submit`.

The framework keeps no state for the component itself. It is your struct, in your struct. That is deliberate: state that you own is state you can save, test and print.

## A widget of your own

When nothing built-in draws what you need, a leaf widget returns its own paint primitives and handles its own events: `Ui::widget`. [Building a widget](https://github.com/glassmere/glassmere/blob/main/docs/widgets.md#a-widget-of-your-own) shows the shape, and `examples/dial-widget` is a complete one built the way a third party would build it, on the public API alone.

Next: [work off the UI thread](effects.md).
