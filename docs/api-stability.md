# What the API promises

An application is written against these crates' signatures. This says which of them are meant to be relied on, what may change, and what keeps a change from happening by accident.

## The surface

`crates/glassmere/tests/snapshots/public-api.snap` is the record of what an application can name in the crates it depends on. A test reads the sources, follows `pub mod` and `pub use` from each crate's root (an item in a private module counts only when something public re-exports it), and compares the result with that file. For each reachable item it records the signature with its generics and bounds, the type of every public field, the payload of every enum variant, the public methods and constants of its `impl` blocks, and the headers of the trait implementations that name it (`From`, `Default`, `Display` and the like). It also records the attributes that are part of the contract: `derive`, `repr`, `non_exhaustive`, `must_use`, `deprecated`, `track_caller`, and `cfg` gates such as `#[cfg(feature = "desktop")]`. Items the workspace's own macros generate, such as the `Style` setters and the `Dirty` flags, are expanded and recorded like any other. A rename, a removal, a changed type or an added parameter cannot slip through unnoticed. Accepting a change is deliberate:

```sh
UPDATE_SNAPSHOTS=1 cargo test -p glassmere --test api
```

The diff is then part of the change, to be read and explained. Anything that appears there is public, except what is marked `#[doc(hidden)]` or sits in a hidden module; anything else is not, whatever its visibility says.

Hidden items are what the framework's own crates share, and promise an application nothing. The snapshot records the hidden modules too (`kernel::` in `glassmere-core`, `filter::` in `glassmere-scene`), because `cargo semver-checks` does not look at them and their diff is where to notice. Cargo may still pair one crate with a later patch of another, so a hidden item that another crate uses changes only with the minor version.

## Tiers

| Tier | What it covers | What may happen to it |
| --- | --- | --- |
| Application surface | `glassmere`: `Ui`, `Style`, `AppOptions`, the controls, the models, `Command`, `Clip`, `Tasks`, `Store`, `CustomWidget` and the types they take. | Additive changes at any time. A breaking one needs a minor version and an entry in the release notes, after a release that deprecates it. |
| Host surface | `Context`, `Event`, `FrameStats`, the renderers, `glassmere-winit`. What a host or a test harness calls, not an application. | The same promise, but it moves more often: this is where new platform work lands. |
| Kernel seam | `glassmere_core::kernel` (the elements, controls and `WidgetKind` hooks that `glassmere-widgets` is built on) and `glassmere_scene::filter`. Hidden, though recorded in the snapshot. | Not a stable API: it changes with the kernel, and an application does not use it. The crates that share it are released together, so `glassmere-widgets` needs the same version of `glassmere-core`; Cargo's `0.2` requirement does not enforce that. |
| Internals | Anything not in the snapshot. Module paths, field order, private types. | Change without notice. An application that reaches one is not supported. |

## Versioning

What 0.2 broke, and the edit that fixes each, is in [MIGRATION.md](../MIGRATION.md).

The workspace is at `0.2`. Before `1.0` a breaking change raises the minor version, which is what Cargo treats as incompatible for a `0.x` crate, so `glassmere = "0.2"` will not pick one up. 0.2 is the release that made the surface ready to stay: its breaking changes (non-exhaustive enums and structs, boxed `Style` fields, the new stroke API) are what let 0.2.x add things without breaking you. After `1.0` the usual semantic versioning applies.

Features are additive: turning one on adds items and never changes what the others do. The default set can gain a feature in a minor release; taking one out of the defaults is a breaking change. 0.2 took `syntax`, `fluent` and `regex` out, so that the defaults are what most applications use: `desktop`, `derive` and `images`.

## What a release can add

Whether an addition breaks an application depends on how the application uses the type, so each kind of type says which uses are covered:

- An enum marked `#[non_exhaustive]` can gain a variant in any release. A `match` on it needs a `_` arm. Closed sets stay exhaustive and gain a variant only in a minor version. In `glassmere` (core): `Axis`, `Cursor`, `Direction`, `Granularity`, `Live`, `MessageArg` (which every message catalog has to format in full), `Motion`, `ResizeEdge`, `RichGranularity`, `SortDirection`, `SwipeDirection`, `TextDecoration`, `TextOverflow`, `TooltipPlacement` and `Weekday`. Besides these, `Affinity` and `TextAlign` in `glassmere-scene`, `ImageFilter` in `glassmere-embedded` and `Value` in `glassmere-markup`. The snapshot is the check: an enum in it without `#[non_exhaustive]` is closed.
- A struct marked `#[non_exhaustive]` is one the framework fills in and the application reads: `FrameStats`, `NodeSnapshot`, `RenderStats`, `GestureResponse`, the error types and the like. It can gain a field in any release, and it cannot be built outside its crate.
- A `#[non_exhaustive]` struct that the host builds is made with its `new`, which takes what has no default, and has its other public fields assigned: `RenderFrame` for `Renderer::render_cached`. It can gain a field in any release as long as `new` sets it to a default, and it cannot be built with a struct literal outside its crate.
- A struct with public fields that implements `Default` is built with `..Default::default()`, or with `..` from another value of the same type: `Style`, `AppOptions`, the `*Options` structs, `Semantics`, `Stroke`, and the items the controls take, `Command`, `MenuItem`, `Tab`, `TreeItem` and `Toast`. It can gain a field in any release. A literal that names every field and has no `..` is not covered.
- Any other struct with public fields, such as `Shadow` or `Gradient`, is a record written out in full. A new field in one is a breaking change and waits for a minor version. `Theme` is one: every token is a field. It has no `Default` and is not `#[non_exhaustive]`, because that would stop `..Theme::dark()` from compiling in an application. Start from `Theme::dark()`, `Theme::light()` or one of the high-contrast themes, change tokens with `..` or `Theme::set_token`, and a token added in a later minor version takes that theme's colour.

## Types of other crates

A few signatures name types of crates the framework builds on: `wgpu` (`Renderer::new`, `Renderer::render` and `CustomDraw` take or carry its `Device`, `Queue`, `TextureFormat`, `TextureView` and `RenderPass`), `cosmic-text` (`glassmere-text` re-exports the whole crate as `glassmere_text::cosmic_text`) and `bitflags` (`Dirty` implements `bitflags::Flags`, and `Dirty::iter` returns its iterator). Those types follow their own crates' versions, not this one's, so a release that moves to a new major version of any of them is a breaking release here, as 0.2 was for wgpu 30.

## Text the test harness prints

The text of `Harness::snapshot_tree`, `snapshot_layout`, `snapshot_accessibility` and `snapshot_scene`, and the CSV header of `FrameRecord::CSV_HEADER`, are outside the signature snapshot, and a release may add to them: a field a node or a primitive did not show before, a column at the end of the header. A snapshot file that holds one changes then. Regenerate it with `UPDATE_SNAPSHOTS=1`, read the diff, and compare a CSV by column name, not by position. The changelog names such a change under Changed.

## Deprecation

Nothing is removed without a release that still has it, marked `#[deprecated]` with the replacement named in the message. A deprecated item keeps working until the next minor version at the earliest, and the release notes say what to write instead.

`0.2` removes `TextDocument::rope` and `Harness::state_mut`, which `0.1.1` deprecated: read the text through `TextDocument`'s own methods, and write `Harness::app_mut`.

## What the compiler already checks

Some mistakes never reach the API at all:

- `tr!` checks a message key and its arguments against the catalog while the crate compiles.
- `style_sheet!` parses a stylesheet with the framework's own parser while the crate compiles, so an unknown property is a build error that names the line.
- `#[derive(Properties)]` checks that every field has an editor for its type.
- Styles, lengths, alignments, colours and models are typed, so a property takes what it means and nothing else.

What is left is checked when a view is declared, and says so plainly: duplicate keys among siblings or dialogs, two enabled commands with one shortcut in a scope, a slider whose range is empty or reversed, grid columns without a finite positive width, list options out of range, a popover with nothing to anchor to, a tooltip with no widget before it, a property default of the wrong type, an unbalanced clip in a custom widget. A debug build panics with the message, because a view that declares them is wrong every frame rather than only sometimes. A release build leaves the offending widget out, keeps the rest of the view, and reports a `DiagnosticKind::Misuse` diagnostic, even with the other checks switched off; two commands with one shortcut both stay, and only the diagnostic is reported. A memo that writes state panics in debug and drops the write in release; a memo derived from itself panics in both, since there is no value to fall back on. Model identities that are not unique are an error from the model's constructor.

## What a panic does

The framework does not catch a panic in `update`, `view`, a handler or a widget's callback. It propagates through the host's event loop, so unless the application catches it around `run` it ends the program, and an `App` or `Context` that a panic interrupted is not promised to be consistent afterwards. Two places catch one on purpose: a job started with `Effects::spawn` ends as if it had returned, with the panic logged on the `glassmere::diagnostics` target, and a decoder that panics on a hostile image makes `ImageError::Panicked` for that file. [State](state.md#work-on-other-threads) says more about jobs.
