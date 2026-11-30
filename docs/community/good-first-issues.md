# Starter tasks

This is how the `good first issue` board is kept, and the first batch of tasks to put on it. Each one was found by looking at the code (the numbers come from `cargo rustc -p <crate> --lib -- -W missing_docs` and the file references from the sources), so each one is real, small, and says where to start.

## What makes a task a good first issue

- It can be finished in an evening by someone who has not read the rest of the code.
- It names the files, and points at an existing example of the same thing done well.
- It says when it is done, as a checklist ending in a command that must pass.
- Someone has said they will answer questions on it. Use the **Starter task** issue form: it asks for all of this.
- It is not a disguised design decision. If the answer depends on taste, discuss it in a Discussion first and write the task afterwards.

Labels: `good first issue` for the board, plus one of `documentation`, `styling`, `example`, `tests`, `platform`, `tooling`. Say in the issue that nobody needs to ask before starting, and unassign a task nobody has touched for a month so that it is findable again.

When a first pull request lands, thank them in the review thread, and ask what was hardest to find. Those answers are the next batch of tasks, and some of them are documentation bugs.

## The first batch

### Documentation

`#![warn(missing_docs)]` is on for `glassmere-testing`, `-icu`, `-fluent`, `-syntax`, `-image`, `-text` and `-derive`, which are fully documented. The same can be done for the rest, one crate at a time, and the lint then keeps it that way. Each task is finished when `cargo rustc -p <crate> --lib -- -W missing_docs` prints no warning, the crate gains `#![warn(missing_docs)]`, and `cargo clippy --workspace --all-targets --all-features -- -D warnings` passes. Describe behaviour you can confirm in the code, and link related items with ``[`Item`]``.

| Task | Undocumented public items |
| --- | --- |
| Document `glassmere-render-cpu` | 6 |
| Document `glassmere-testing`'s remaining surface, if any, and add a runnable example to `Harness`'s docs | 0 items, example missing |
| Document `glassmere-markup` | 35 |
| Document `glassmere-devtools` | 61 |
| Document `glassmere-scene`, in slices: geometry (`Point`, `Size`, `Rect`, `Affine`), colour and brushes, paths, text types, `Primitive` | 161 |

### Styling tokens

- **Toast kinds are not theme tokens.** `crates/glassmere-core/src/ui/toasts.rs:21-23` colours success, warning and error toasts with fixed RGB values, so they do not follow a custom theme or a stylesheet's `token`. Add `success`, `warning` and `danger` tokens to `Theme` (see how `accent` is defined and read in `theme.rs`, including `Theme::token` and `set_token`), use them there, document them in `docs/styling.md`, and add a test that a stylesheet can override one.
- **The window close button's hover and pressed colours are constants** (`crates/glassmere-core/src/window.rs:142-143`), chosen to match Windows. Decide with a maintainer whether they should be tokens; if so, do the same as above.

### Examples and tests

- **An example for `Ui::memo`.** `docs/state.md` describes it, but no example uses it. Add a short one that shows a large list's header declaring less, with the inspector's Diagnostics and Frames tabs as the way to see the difference.
- **A snapshot test for the mini IDE and the dashboard** (`examples/ide.rs`, `examples/dashboard.rs`), in the style of `crates/glassmere-testing/tests/harness.rs`.

### Platform edge cases

These need a machine or session that the maintainers do not have at hand, so a report is as valuable as a fix. [`docs/limitations.md`](../limitations.md) lists what has not been tried; each task is to try it, and send a pull request that changes the sentence to what you found.

- **Clipboard on GNOME.** "Compositors without a data-control protocol, such as GNOME's Mutter, have not been tried." Copy and paste text between a Glassmere text field and another application.
- **macOS by hand.** "macOS builds and runs the test suite in CI, but nobody has used applications on it by hand." Run `application`, `controls` and `docking`, and note what is wrong.
- **Orca on Linux, NVDA or Narrator on Windows, VoiceOver on macOS.** Open `controls` and describe what is announced for a button, a checkbox, a text field and a combo box.
- **The `platform` feature on macOS** (file dialogs, notifications, tray, menus), with `examples/platform.rs`.
