# Futures in `Effects`

**Status:** proposal. Nothing here is implemented; the recipes in [state](../state.md#futures) work today.

## The question

`Effects::spawn(key, job, message)` runs a closure on a thread and delivers what it sends as `message(value)`. Should there also be a `spawn_future`, so that an application written on `tokio`, `smol` or `async-std` does not need to write the closure?

## What works today

A future runs inside a job with `Handle::block_on` (tokio) or `pollster::block_on` (a future that needs no runtime of its own). The job is an ordinary `Effects::spawn` job, so it keeps everything a job already has: a key, supersession, cancellation, and delivery in a batch of its own. The `pollster` form was compiled and run against this release; the tokio form was not, because tokio is not a dependency of this repository.

## What a `spawn_future` would have to decide

| Question | Why it is hard here |
| --- | --- |
| Who polls the future? | The framework deliberately starts no executor. Polling needs a waker and somewhere to run, so either it blocks a thread per job (what the recipe does, with no gain), or it takes the application's executor. |
| Which executor? | A future written for one runtime may need that runtime's context, and runtimes spawn differently. A trait to plug in an executor (`Spawner`, which does not exist) would be installed in `AppOptions`, so every application pays a concept to save a few lines. |
| What does cancelling mean? | Today cancelling is cooperative: the framework stops delivering what a cancelled or superseded job sends, and the job has to look at `out.cancelled()` to stop. A future can be dropped at its next `await`, which is better, but only when the framework owns the polling. |
| `Send` bounds | A thread-per-job closure needs `Send + 'static`, and so does its result type. tokio's `spawn` asks the same of a future, and its `spawn_local` does not ask for `Send`. |

## Recommendation

Not in 0.2.0. Ship the recipes, which cost nothing, and see whether people ask for more. If they do, the smallest design that earns its place is a **blocking helper with cancellation**, not an executor:

```rust
effects.spawn_future("fetch", async move { fetch().await }, Msg::Fetched);
```

which runs on its own thread with `pollster`-style polling, and drops the future at its next `await` when the key is superseded or cancelled, by polling a flag in the waker loop. That adds real value over the recipe (prompt cancellation) and still starts no executor. It would not run futures that need tokio's reactor, and the documentation would say so and point at the `Handle::block_on` recipe.

An executor plug-in (`AppOptions::spawner`, which does not exist) is a larger decision and belongs with the web target, where a job that is an OS thread is one of the things [limitations](../limitations.md) lists as not working yet, and a future would have to run on the browser's event loop. That makes it a 0.3 question, to be decided together with it.
