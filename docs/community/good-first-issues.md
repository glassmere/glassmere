# Starter tasks

This is how the `good first issue` board is kept, and the first batch of tasks to put on it. Each one was found by looking at the code (the file references are to the sources as they stand), so each one is real, small, and says where to start.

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

`#![warn(missing_docs)]` is on in every published crate that has a library except `glassmere-win32`, and `cargo rustc -p <crate> --lib -- -W missing_docs` prints no warning for any of them. `glassmere-win32` is empty except on Windows (`#![cfg(windows)]`), so the lint cannot be run for it anywhere else.

- **Document `glassmere-win32` and turn the lint on.** Reading `crates/glassmere-win32/src/lib.rs`, three public enum variants have no doc comment: `CaptionEvent::Left`, `CaptionInput::Left` and `CaptionInput::Up`. Document them (see how `CaptionInput::Down` and `Hover` are written), add `#![warn(missing_docs)]` next to `#![cfg(windows)]`, and on a Windows machine check that `cargo rustc -p glassmere-win32 --lib --all-features -- -W missing_docs` prints no warning and `cargo clippy -p glassmere-win32 --all-targets --all-features -- -D warnings` passes. The lint, not this list, says whether any item was missed.

### Styling tokens

- **Toast kinds are not theme tokens.** `crates/glassmere-core/src/ui/toasts.rs:21-23` colours success, warning and error toasts with fixed RGB values, so they do not follow a custom theme or a stylesheet's `token`. Add `success`, `warning` and `danger` tokens to `Theme` (see how `accent` is defined and read in `theme.rs`, including `Theme::token` and `set_token`), use them there, document them in `docs/styling.md`, and add a test that a stylesheet can override one.
- **The window close button's hover and pressed colours are constants** (`CLOSE_HOVER` and `CLOSE_PRESSED`, `crates/glassmere-core/src/window.rs:160-161`), which the source calls the one colour every desktop agrees on for closing. Decide with a maintainer whether they should be tokens; if so, do the same as above.

### Examples and tests

- **An example for `Ui::memo`.** `docs/state.md` describes it, but no example uses it. Add a short one that shows a large list's header declaring less, with the inspector's Frames tab (its declare time) as the way to see the difference.
- **A snapshot test for the mini IDE and the dashboard** (`examples/ide.rs`, `examples/dashboard.rs`). Both already have `Harness` tests of behaviour in their `mod tests`, but neither calls `assert_snapshot`. Add one each, in the style of `crates/glassmere-testing/tests/harness.rs`.

### Platform edge cases

These need a machine or session that the maintainers do not have at hand, so a report is as valuable as a fix. [`docs/limitations.md`](../limitations.md) lists what has not been tried; each task is to try it, and send a pull request that changes the sentence to what you found.

- **Clipboard on GNOME.** "Compositors without a data-control protocol, such as GNOME's Mutter, have not been tried." Copy and paste text between a Glassmere text field and another application.
- **macOS by hand.** "macOS builds and runs the test suite in CI, but nobody has used applications on it by hand." Run `application`, `controls` and `docking`, and note what is wrong.
- **Orca on Linux, NVDA or Narrator on Windows, VoiceOver on macOS.** Open `controls` and describe what is announced for a button, a checkbox, a text field and a combo box.
- **The `platform` feature on macOS** (file dialogs, notifications, tray, menus), with `examples/platform.rs`.
