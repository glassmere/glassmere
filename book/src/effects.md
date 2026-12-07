# Work off the UI thread

`update` must be quick, because the window waits for it. Anything slow, such as saving a file, searching a large set or calling a server, belongs on another thread, and its answer comes back as a message like any other.

The request goes through `Effects`, the second argument of `update`:

```rust,ignore
{{#include ../snippets/examples/tasks_effects.rs:message}}
```

```rust,ignore
{{#include ../snippets/examples/tasks_effects.rs:update}}
```

`effects.spawn(key, job, message)` runs `job` on a thread. What the job sends with `out.send_blocking(value)` arrives later as `message(value)`: `update` runs on it in the next batch, along with whatever else is waiting, and the view runs after that batch's updates. Three properties make this safe to build on:

- **A newer job under the same key supersedes the older one**, whatever type of value each sends, and nothing the old one sends is delivered. Search-as-you-type is correct by construction: the answer to a stale query can never overtake the current one. A component's `effects.map(..)` has keys of its own, so two components can both spawn "load" without touching each other's job.
- **A job can be cancelled** (`effects.cancel("save")`), and it can look: `out.cancelled()` tells a long-running loop to stop at its next check.
- **No executor is started.** `effects.spawn` runs the job on a thread of its own. `Effects::channel` is the plainer form when messages arriving from anywhere are all you need: it hands you a sender to use from a runtime or a library that has threads of its own.

## Other things `Effects` does

All of it follows the same rule: you ask in `update`, and the answer, if there is one, comes back as a message.

| Effect | What it does |
| --- | --- |
| `toast`, `toast_with` | Show a message that goes away |
| `copy`, `paste` | The clipboard |
| `choose_files` | A native file dialog (`platform` feature) |
| `set_theme`, `set_messages`, `set_format` | Theme and localization |
| `open_window`, `close_window` | More windows, sharing one `update` |
| `request_focus` | Move keyboard focus to a widget by key |

The view in this chapter shows the matching idiom for the UI: a button is `enabled(!self.saving)` while the job runs, so the user cannot start a second one.

```rust,ignore
{{#include ../snippets/examples/tasks_effects.rs:view}}
```

Next: [themes, tokens and stylesheets](theming.md).
