# State, messages and identity

Now a real shape of state: a list of tasks you can add to, tick off and remove.

## The model

Your data is plain Rust. The framework stores none of it:

```rust,ignore
{{#include ../snippets/examples/tasks_state.rs:model}}
```

## The messages

One variant for each thing the user can do, carrying exactly what `update` needs to know:

```rust,ignore
{{#include ../snippets/examples/tasks_state.rs:message}}
```

Notice that `Toggle` carries the *id* of the task, not its index. An index goes stale the moment the list changes; an id does not.

## Update

```rust,ignore
{{#include ../snippets/examples/tasks_state.rs:update}}
```

There is nothing special about it. It is a `match` that changes fields. That makes it easy to read, easy to test, and easy to log.

## View

```rust,ignore
{{#include ../snippets/examples/tasks_state.rs:view}}
```

Three things to notice.

**Handlers are values.** `ui.checkbox(label, checked, |done| Msg::Toggle(id, done))` takes a function from what the widget reports to your message. The text field takes `Msg::Draft`, a tuple variant used directly as the function.

**The view is a loop.** There is no diffing to write. The tasks are a `for`, and tomorrow they can be a `filter().map()`.

**`ui.keyed` names a widget from your data.** This needs a closer look.

## Identity

A widget with no explicit key is identified by *where in your code it was declared*, and by how many siblings the same line declared before it. That is why a widget declared inside an `if` does not change the identity of the widgets declared after it.

A loop is the one place where that is not enough: one line declares many widgets, told apart only by their order. Delete the first task and every row below it moves up one, so the framework would believe the *second row's checkbox* is now the first. The focus ring, the hover state and the half-typed text of a row would all jump to the wrong task.

`ui.keyed(task.id.to_string(), |ui| ..)` names a widget from the data instead: the next one declared inside the closure. Here that is the row, so the row of task 7 is the row of task 7, whatever its position, and its checkbox and button keep their state when siblings come and go. Put the widgets of one item in a container and key the container: a key names only the next widget declared, so a second widget declared beside it inside the closure would be identified by where it is declared and its order, as an unkeyed widget in a loop is. The rule is short: **in a loop over data that can be inserted into, removed from or reordered, key by id.**

A key that changes every frame throws all of this away. After eight frames in a row in which a container's children are all replaced, the framework says so in the inspector as an `UnstableIds` warning, and prints it once on stderr (the checks are on in debug builds).

## Fields without a message each

A form with twenty fields doesn't need twenty variants. `glassmere::app::bind` and `change` give one message a place to carry a change to any field. [State](https://github.com/glassmere/glassmere/blob/main/docs/state.md#fields-without-messages) describes the pattern, and `examples/bindings.rs` is a form written that way.

Next: [layout and style](layout.md).
