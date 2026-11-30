# Futures in `Effects`

**Status:** proposal. Nothing here is implemented; the recipes in [state](../state.md#futures) work today.

## The question

`Effects::spawn(key, job, message)` runs a closure on a thread and delivers what it sends as `message(value)`. Should there also be a `spawn_future`, so that an application written on `tokio`, `smol` or `async-std` does not need to write the closure?

## What works today

A future runs inside a job with `Handle::block_on` (tokio) or `pollster::block_on` (anything that needs no runtime's reactor). Both were compiled against this release. The cost of the recipe is two lines, and it keeps everything a job already has: a key, supersession, cancellation, and delivery in a batch of its own.

## What a `spawn_future` would have to decide

| Question | Why it is hard here |
| --- | --- |
| Who polls the future? | The framework deliberately starts no executor. Polling needs a waker and somewhere to run, so either it blocks a thread per job (what the recipe does, with no gain), or it takes the application's executor. |
| Which executor? | tokio futures need a runtime context, smol's do not, and they spawn differently. A trait to plug in an executor (`Spawner`) would be installed in `AppOptions`, so every application pays a concept to save two lines. |
| What does cancelling mean? | Today a cancelled job's messages are dropped, and the job looks at `out.cancelled()`. A future can be dropped at its next `await`, which is better, but only when the framework owns the polling. |
| `Send` bounds | A thread-per-job closure needs `Send + 'static`; so does a future on a multi-threaded runtime, but not on a local one. |

## Recommendation

Not in 0.2.0. Ship the recipes, which cost nothing and are tested, and see whether people ask for more. If they do, the smallest design that earns its place is a **blocking helper with cancellation**, not an executor:

```rust
effects.spawn_future("fetch", async move { fetch().await }, Msg::Fetched);
```

which runs on its own thread with `pollster`-style polling, and drops the future at its next `await` when the key is superseded or cancelled, by polling a flag in the waker loop. That adds real value over the recipe (prompt cancellation) and still starts no executor. It would not run futures that need tokio's reactor, and the documentation would say so and point at the `Handle::block_on` recipe.

An executor plug-in (`AppOptions::spawner`) is a larger decision and belongs with the web target, where there are no threads to block and a future has to run on the browser's event loop. That makes it a 0.3 question, to be decided together with it (see the WebAssembly note in [limitations](../limitations.md)).
