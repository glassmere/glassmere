# Extending the framework

Each guide lists the files to change, in the order to change them, and the check that says it is done. They describe the code as it is. When a path here stops existing, change this page in the same pull request that moved it. [Architecture](architecture.md) explains how a frame works. [CONTRIBUTING](../CONTRIBUTING.md) has the branches, the lints and the commit rules, and asks every feature to add or update an example.

- [Adding a widget](#adding-a-widget)
- [Adding a style property](#adding-a-style-property)
- [Adding a renderer primitive](#adding-a-renderer-primitive)
- [Adding a platform request](#adding-a-platform-request)
- [Adding a message catalogue string](#adding-a-message-catalogue-string)
- [Adding a host](#adding-a-host)
- [Adding a role or an action](#adding-a-role-or-an-action)
- [Decisions](#decisions)

## Adding a widget

Put it in the first place that fits:

| Where | When | What it can reach |
| --- | --- | --- |
| An application crate | It draws itself from primitives and keeps its own state. | The public API only. |
| `glassmere-widgets` | It belongs to the framework and needs kernel hooks: eased thumbs, its own press and key handling, a role of its own, a fill for its box. | The public API and `glassmere_core::kernel`, a hidden module that the API snapshot records, though it is not a stable API. |
| `glassmere-core` | It needs an engine on `Context`: virtual rows, an editor, a window-wide drag. | Everything. |

A widget that needs none of the kernel's private state belongs in an application crate. What stays in the core, and why, is in [architecture](architecture.md#anatomy-of-a-built-in-widget).

### In an application crate

`examples/dial-widget` is the model: a normal crate that depends on `glassmere` and on nothing private to it. [Widgets](widgets.md#a-widget-of-your-own) has the details of each step.

1. State is a struct the application owns (`Dial` in `examples/dial-widget/src/lib.rs`), changed only from `update`.
2. Declare it with `Ui::widget(style, WidgetBuilder::new(|input: &WidgetInput| CustomWidget { .. }))`, inside `Ui::keyed` when a view places several. Read `Ui::theme` before the closure, which is given a `WidgetInput` and not the `Ui`.
3. Ask for events in `CustomWidget::input` (an `EventArea`) and turn them into messages with `WidgetBuilder::on_event`. A widget that uses the arrow keys captures and consumes the keyboard, or the page under it scrolls too. A widget whose role is pressed can use `WidgetBuilder::on_click` instead.
4. Say what it is in `Semantics`: a `Role`, a `label`, `focusable`, and `value` and `numeric` for a widget that holds a number. A role that is pressed (`Button`, `Link`, `Checkbox`, `Radio`, `Tab`, `MenuButton`, `MenuItem`, `Option`) opts into activation. Without `value` and `numeric` a screen reader reads nothing.
5. Test it with `glassmere-testing` as a dev-dependency: `Harness::app`, `run`, `find`, `focus`, `press`, `event`, `state` and `snapshot_accessibility`, as `examples/dial-widget/tests/dial.rs` does. Assert state and the accessibility snapshot, not pixels.
6. Show it in an example, as `examples/dial-widget/examples/dials.rs` does.

### In `glassmere-widgets`

`crates/glassmere-widgets/src/switch.rs` is the model, and `spinner.rs` is the simplest, with no message. The crate is `#![no_std]` with `forbid(unsafe_code)`: import from `alloc`.

1. Add `<name>.rs` with `mod <name>;` and `pub use <name>::<Type>;` in `lib.rs`. The builder is a `#[must_use]` struct with `new` and, for a style of its own, `style`. `from_text!(Type)` lets a plain text stand for it when its first field is the text.
2. Write the declaration as `#[track_caller] pub(crate) fn name<'a, M: 'static>(ui: &mut Ui<'a, M>, ..) -> Response<'a>`. It takes `ui.next_key()`, pushes `ui.push(Element { text, style, enabled: ui.enabled, control: Control::Widget(Box::new(State { .. })), ..Element::new(key, Kind::X) })` and, for a widget that sends a message, calls `ui.set_handler(Handler::Message(message))`. Without `#[track_caller]` every call is identified by the line inside the function, so widgets are told apart by order only. `crates/glassmere-widgets/tests/identity.rs` pins this.
3. The state type is `Clone + PartialEq + Debug + Send + Sync` and implements `WidgetKind`. Reconciliation compares the old value with the new one, and a difference repaints. Every hook has a default. Implement what the widget needs: `label`, `checked`, `selected`, `expanded`, `value`, `numeric` and `role` for accessibility; `name` for the inspector; `knob` for an eased thumb; `paint`, `paint_over`, `background` and `cursor` for drawing and the pointer over it; `press`, `drag`, `key`, `activate`, `set_number`, `take_number` and `shortcut` for input; `focus_stop`, `flags` and `lead` for how the kernel treats the node, which step 4 explains. `crates/glassmere-core/src/widget_kind.rs` says that a hook is added when the first widget that needs it is moved onto the trait, not before.
4. Declare `Kind::Widget` and state through the hooks what the kernel would read from a `Kind`, so that it names no widget. `role`: a pressed role (`Button`, `Link`, `Checkbox`, `Radio`, `Tab`, `MenuButton`, `MenuItem` or `Option`) makes the node activatable by a click and the `Activate` action, and by Enter and Space when it is also a `focus_stop`, and `Role::Radio` also joins the radio set of its parent, where Tab stops at the chosen one and the arrow keys choose another. `focus_stop`: a stop of the Tab order. `flags`: `TEXT_LEAF` when its text is measured and placed as a label's, `TAKES_VALUE` when a `form_field` around it labels it, `SWITCH` when assistive technology reads it as a switch, and `HANDLE` when it is dragged with the pointer or the arrow keys (the kernel then hands it the pointer its `press` captured, through `drag`, lets a finger drag it where it would pan, and leaves the arrow keys to it). `lead`: the room before its text, for a mark it draws there. `background`: what fills its box in the state it is in. `name`: what the inspector and the text dumps of the harness call it. `Spinner`, `Progress`, `Switch`, `Radio`, `Checkbox` (`widgets/checkbox.rs` in the core), the header of `Collapsible`, the grid of `Calendar` and the dividers and handles of `widgets/split.rs` and `widgets/dock.rs` are all `Kind::Widget`. A new variant of `Kind` (in `crates/glassmere-core/src/ui.rs`) is only for a layout role or an engine that the kernel runs, as `Kind::Slider` is for the numeric track, and it is a kernel change: add it to the matches in `crates/glassmere-core/src/tree/node.rs` and in the other files that name a `Kind`, `tree/events.rs` and `ui/form.rs`.
5. Add the method to the `UiWidgets` trait in `lib.rs`, documented and `#[track_caller]`, and to its impl, which calls the function. `glassmere` re-exports the crate with `pub use glassmere_widgets::*`.
6. Accept the change to the public surface: `UPDATE_SNAPSHOTS=1 cargo test -p glassmere --test api`, then read the diff of `crates/glassmere/tests/snapshots/public-api.snap`.
7. Test it in `crates/glassmere-widgets/tests/`. Drive a `Context` with the core's `tests/support` (`Driven`, `Host`, `act`, `center`), which a test includes with `#[path = "../../glassmere-core/tests/support/mod.rs"] mod support;`, as `calendar_widget.rs` does for the calendar. `glassmere-testing` is not available there, as it depends on `glassmere-widgets`: `Harness` tests live in that crate, in markup, in the designer, in the facade and in application crates.
8. Add the method to the matching row of the table in [widgets](widgets.md), an example that shows it, and a line to the changelog.

Run `cargo clippy -p glassmere-widgets --no-default-features --all-targets`. CI does this for the crate and builds it for a bare-metal target.

## Adding a style property

Take `z_index` as the model. `crates/glassmere-core/tests/z_index.rs` is its test. It does not need every step below, so skip a step that does not apply.

1. `crates/glassmere-core/src/style.rs`: the public field on `Style`, with its documentation, and its value in `impl Default for Style`. A text property that inherits is an `Option<T>`, where `None` takes the parent's value, and resolves in `crates/glassmere-core/src/style/text.rs` (`ResolvedText`, `Style::resolve_text`, `ResolvedText::text_style`). It reaches shaping through `TextStyle` in `glassmere-scene`.
2. `crates/glassmere-core/src/style/builder.rs`: a setter. `setter!(name, field, Type, "Doc.")` writes the plain ones and requires a doc string. With `some` or `boxed` before the doc, as in `setter!(name, field, Type, boxed, "Doc.")`, the value is wrapped in `Some` or `Some(Box::new(..))`.
3. `crates/glassmere-core/src/stylesheet.rs`: parse the line in the group function it belongs to. The seven functions in `GROUPS` are `apply_size`, `apply_grid`, `apply_motion`, `apply_box`, `apply_radius`, `apply_paint` and `apply_text`. A group returns `Ok(false)` for a key that is not its own before it reads the value, because `Style::is_property` asks every group with an empty value. An error is a `String` that names the property and the value. A property a state can set (`hover.background`) is also in `STATE_PROPERTIES` and `apply_state`.
4. The engine, by what the property changes. Layout: map it in `Style::layout` (`crates/glassmere-core/src/style/engine.rs`); `update_node` in `tree/run.rs` compares `Style::layout` of the old and the new style and raises `Dirty::LAYOUT` when they differ. Paint: read it in `tree/paint.rs`, `tree/appearance.rs` (what depends on hover, press or focus) or `tree/control_paint.rs`; any other change to the style already raises `Dirty::STYLE | Dirty::PAINT`. Text: a changed resolved text style is measured again and raises `Dirty::TEXT`. The table in [architecture](architecture.md#invalidation) lists the flags, and `crates/glassmere-core/tests/docs_invalidation.rs` pins them.
5. `crates/glassmere-core/src/ui/controls.rs`: `reveal_styles` moves the properties that place or hide a node, from a password field's style to its row. Add the property to its `lift!` list when it does that.
6. Size: `crates/glassmere-core/tests/style_size.rs` fails when `Style` grows past 560 bytes. A property that most nodes never set is an `Option<Box<T>>`, set with the `boxed` form.
7. Tests. The first list of `is_property_knows_the_names_set_property_accepts_whatever_the_value` in `crates/glassmere-core/tests/styling.rs` is a sample, and no test lists every property: add the name there when it is a new kind of property (a state property, say). Write a test of the effect with `Context::run`, `MonospaceMeasurer`, `hit_test` and `scene()`, as `z_index.rs` does. A property that changes pixels also gets a test in `crates/glassmere-render-cpu/tests/`, as `text_overflow.rs` does.
8. Docs: the table in the documentation of `StyleSheet` (`stylesheet.rs`), which `the_public_stylesheet_reference_lists_every_property_the_parser_accepts` in `crates/glassmere-core/tests/docs_stylesheet.rs` fails without, the table or the section of [styling](styling.md), which `docs_stylesheet.rs` and `docs_style.rs` pin, a row of [from the web](from-the-web.md) when it maps a CSS property, and a line in the changelog.
9. Surface: `UPDATE_SNAPSHOTS=1 cargo test -p glassmere --test api` adds two lines, the field and the setter. A new field is not a breaking change, because `Style` is built with `..Default::default()` ([API stability](api-stability.md)).

Markup needs nothing: `glassmere-markup` reads properties through `Style::is_property` and `Style::set_property`, and the designer builds on it. The designer offers names from `PROPERTIES` in `crates/glassmere-designer/src/lib.rs` while one is typed. Add the name there if it should be offered.

The test of a property can start like this:

```rust
#[test]
fn z_index_is_a_field_a_setter_and_a_stylesheet_property() {
    assert_eq!(Style::default().z_index, 0);
    assert_eq!(Style::default().z_index(3).z_index, 3);
    let mut style = Style::default();
    style.set_property("z-index", "-2").unwrap();
    assert_eq!(style.z_index, -2);
    assert!(Style::is_property("z-index"));
    assert!(style.set_property("z-index", "high").is_err());
}
```

## Adding a renderer primitive

`Primitive` in `glassmere-scene` is the contract between the core and the renderers, and it is `#[non_exhaustive]`. A primitive that only one renderer draws makes the two disagree, so a new one is added to both, or is skipped on purpose and written down.

1. `crates/glassmere-scene/src/lib.rs`: the variant, with every field documented. The crate is `no_std`. `Primitive::translated` matches without a fallback, so the crate does not compile until it handles the variant.
2. The core produces it: from `Style` in `crates/glassmere-core/src/tree/paint.rs`, from a control in `control_paint.rs`, or from a widget's `WidgetKind::paint`. `overwrite` in `tree/paint_chunk.rs` copies a variant it does not know by cloning, so it needs a change only to avoid an allocation. Damage comes from the node's area, not from the primitives: `painted_area` in `tree/paint.rs` grows the clip by a shadow's reach. A primitive that draws outside its node's clip has to be added there, or the area around it is never repainted.
3. The CPU renderer: an arm in the `match primitive` of `crates/glassmere-render-cpu/src/frame.rs`, ahead of the arm that ends in `debug_assert!(false, "unhandled primitive ..")`. Larger work goes in its own file, as `shadow.rs` does.
4. The wgpu renderer: an arm in `crates/glassmere-render-wgpu/src/renderer/record.rs`, which ends the same way. The geometry is built in `recording.rs`; the pipeline in `renderer/pipelines.rs`; the draw in `renderer/draw.rs`; the shader is a `.wgsl` file in `src/`. Blend in linear light, as [renderers](renderers.md#colour) says.
5. The embedded renderer, `crates/glassmere-embedded/src/renderer.rs`, draws nothing for a variant it does not know. Add an arm when it can draw it, or leave it out and keep the table in the crate's documentation and in [embedded](embedded.md) true.
6. The test harness: `Harness::snapshot_scene` in `crates/glassmere-testing/src/lib.rs` prints an unknown variant with `{:?}`. Add an arm for a compact line.
7. Docs and surface: the table of primitives in [renderers](renderers.md), and `UPDATE_SNAPSHOTS=1 cargo test -p glassmere --test api`, which adds a `variant Primitive::..` line.
8. Tests. A CPU test in `crates/glassmere-render-cpu/tests/`; `docs_primitives.rs` shows how to render a list of primitives and read a pixel. Put the primitive in the scene of `crates/glassmere-render-cpu/tests/compare_gpu.rs` (`scene()`, or a function of its own, as `paths()` is) with a test marked `#[ignore = "requires a graphics adapter"]`; it renders both ways at scales 1, 1.25 and 2 and bounds the difference. A GPU-only test goes in `crates/glassmere-render-wgpu/tests/gpu.rs`. Run them where an adapter exists: `cargo test -p glassmere-render-cpu --test compare_gpu -- --ignored --test-threads=1`, as the `gpu` job does. `damage.rs` renders every frame with and without damage and compares the bytes: it fails when a primitive paints outside the area the core reported.

## Adding a platform request

A request flows from `update` to the core, to the host, to the operating system. A desktop notification is the smallest whole path, and `Effects::window_command` is the one that goes to the window.

1. The value type, in `crates/glassmere-core/src/platform.rs` (`Notification`, `FileRequest`, `Menu`, `Tray`) or `window.rs` (`WindowCommand`). It says what is asked for and what comes back, and nothing in it draws or calls the OS.
2. `crates/glassmere-core/src/app/effects.rs`: a field of `Requests` and an `Effects` method that fills it, aimed with `self.target()` when it belongs to one window. A request that answers later takes a message closure, kept by the `Sink` trait as `paste` and `files` are, and the answer arrives in a later batch. The field's initial value goes in `crates/glassmere-core/src/app/driver.rs`, where `AppDriver::new` makes `Requests`.
3. `Context::apply_requests` in `crates/glassmere-core/src/tree/handlers.rs` moves what is aimed at its window into the `Context`, which has a field for it in the part that serves it, declared in `tree.rs` (`HostLink` for what the host takes, `WindowState` for what a window asks, `FileState` for files). `tree/host.rs` gives the host a `take_*` method (`take_notifications`, `take_window_commands`, `take_file_request`) and, for an answer, a `set_*` method (`set_chosen_files`). What the host tells the view without being asked is a value set on the `Context` before it declares (`set_window_info`, `set_clip`) or an `Event`.
4. The winit host: `Application::platform_requests` in `crates/glassmere-winit/src/application/requests.rs`, which runs between frames because a dialog may run a message loop of its own there. It takes the request from the context and carries it out, either on the window (`set_minimized`) or through `crates/glassmere-winit/src/platform.rs`. An answer that comes later arrives through a channel kept in the `Application`, as `file_dialog` is. That module is behind the `platform` feature, and its `disabled` module holds stubs that log a `tracing` warning, so a build without the feature drops the request and nothing else changes. A `match` on a `#[non_exhaustive]` request ends in `debug_assert!(false, "unhandled ..")`.
5. Per-OS code goes inside those functions under `#[cfg(windows)]`, `#[cfg(not(windows))]` and `#[cfg(target_os = "macos")]`, as `notify` does for urgency and for the Windows app id.
6. Unsafe code goes in `crates/glassmere-win32/src/lib.rs`, only when Windows needs a raw call. A crate of the workspace does not get `unsafe` of its own. The crate is `#![cfg(windows)]` and empty elsewhere. Expose a safe function that takes plain types (a window is an `isize`), and put a `// SAFETY:` comment on every `unsafe` block: `#![deny(clippy::undocumented_unsafe_blocks)]` fails the build without one. A new `windows-sys` feature is added in `crates/glassmere-win32/Cargo.toml`. The winit host calls it under `#[cfg(windows)]`, as `platform::notify` calls `register_app_id`.
7. Other hosts do nothing: `glassmere-embedded` and the test harness leave a request unanswered. State it in the request's documentation, as `platform.rs` does ("a host that cannot do one of them does not"), and in [platform](platform.md) and [limitations](limitations.md) for the platforms where it was not tried.
8. Tests. The core test plays the host, as `crates/glassmere-core/tests/platform.rs` does: send a message, run a frame, call `take_*`. A host unit test goes in `crates/glassmere-winit/src/` (`desktop/tests.rs`, `platform.rs`); a safe wrapper in the win32 crate gets a `#[cfg(test)]` module, as `app_id_tests` does. What a script can drive goes in `scripts/test-*.ps1` and `.github/workflows/desktop.yml`. What needs a person goes in the checklist of [host testing](host-testing.md).

## Adding a message catalogue string

The framework's own texts are English in `BUILTIN_MESSAGES`, and each shipped language has the same keys.

1. `crates/glassmere-core/src/messages.rs`: add `("glassmere-<area>-<name>", "Text")` to `BUILTIN_MESSAGES`. Every key starts with `glassmere-` and is unique, which the test in that file checks. An argument is written `{ $name }`. A value is a `MessageArg::Text` or a `MessageArg::Number`.
2. Look it up where the control declares: `ui.tr("glassmere-..")` in a widget, or `ui.context.tr("glassmere-..", &[("name", value.into())])` inside the core. A key found nowhere is shown as itself and listed by `Context::missing_messages`.
3. Add the same key to `crates/glassmere-fluent/locales/cs.ftl` and `de.ftl`, one line each, as `key = text`. `FRAMEWORK_CATALOGS` in `crates/glassmere-fluent/src/lib.rs` embeds them. A new language is a new `locales/<tag>.ftl` and an entry in that constant.
4. `shipped_catalogs_translate_every_built_in_key_and_nothing_else` in `crates/glassmere-fluent/tests/messages.rs` fails when a language lacks a key, has an empty text, has a key the framework does not, or does not use the same arguments as the English text. It passes `name`, `month` and `year`, so a new argument name is added to its `args`.
5. Test the English text as `a_builtin_message_inserts_text_as_it_is_and_writes_numbers_plainly` does in `crates/glassmere-core/tests/docs_commands_toasts_tasks.rs`.

An example, as the line already is in the files:

```text
// crates/glassmere-core/src/messages.rs
("glassmere-palette-empty", "No command matches."),
// crates/glassmere-fluent/locales/de.ftl
glassmere-palette-empty = Kein Befehl passt.
```

An application's own strings are not in `BUILTIN_MESSAGES`. Write the key in the catalogs of the application (`examples/locales/en.ftl`, `cs.ftl`), look it up with `tr!(ui, "key", name = value)` and name the default catalog under `[package.metadata.glassmere]` in the manifest so that the build checks the key and its arguments. `crates/glassmere/tests/tr_macro.rs` is the test, and [text](text.md#localization) has the rest.

## Adding a host

A host is what gives a `Context` a window or a screen: the clock, the input, a renderer and the requests a view makes. [Hosts](hosts.md) lists the turn it runs and what it answers. `glassmere-embedded` is the smallest real one, and `glassmere-winit` the largest.

1. A crate that depends on `glassmere-core` and `glassmere-scene`, and on a renderer (`glassmere-render-cpu`, or its own drawing of `Context::scene()`). Add it to `members` and to `[workspace.dependencies]` of the root `Cargo.toml`, and to `CRATES` in `crates/glassmere/tests/api.rs`, so that its public items are recorded in the snapshot.
2. The turn of [hosts](hosts.md#one-turn): `set_now`, input, `AppDriver::frame` (or `batch_in` and `declare` for several windows), the `take_*` calls, drawing and sleeping. A host that drives no `App` calls `Context::run` instead.
3. The wake. `AppDriver::new(wake)` takes a callback that other threads call after they queue a message. It has to ask the host's loop for a turn from any thread, and answer `false` once the host is gone. A host without threads gives it `|| true`, as `Host` in `crates/glassmere-core/tests/support/mod.rs` does.
4. The requests. Carry out the ones the host can, and say which it does not. A request a host ignores is left unanswered, so state that in the crate's documentation, in [platform](platform.md) and in [limitations](limitations.md).
5. A feature of the facade, when applications should reach it as `glassmere::name`: an optional dependency and a feature in `crates/glassmere/Cargo.toml`, a `#[cfg(feature = "..")] pub use` in `crates/glassmere/src/lib.rs`, a line in the feature list of its documentation, and `UPDATE_SNAPSHOTS=1 cargo test -p glassmere --test api --all-features`.
6. A host for a target without `std` uses `glassmere-core` and `glassmere-scene` without their default features, and goes in the bare-metal step of `.github/workflows/ci.yml` beside `glassmere-embedded`.
7. Tests. A test that plays the loop with the hardware replaced by fakes, as `crates/glassmere-core/tests/docs_hosts.rs` does for the desktop turn and `crates/glassmere-embedded/tests/docs_firmware_loop.rs` for the firmware loop. Whatever needs a real window or a person goes in [host testing](host-testing.md).
8. Docs: a page or a section for the host, and its line in the layer diagram of [architecture](architecture.md#where-the-code-lives).

## Adding a role or an action

A `Role` says what a node is to assistive technology, and an `Action` is what assistive technology (or another host) asks a node to do. Both are `#[non_exhaustive]` and live in `crates/glassmere-core/src/tree/types.rs`.

For a role:

1. The variant in `Role`, with its documentation.
2. Who reports it. A built-in node gets its role in `Node::semantics` (`tree/node.rs`), from its `Control` and `Kind`. A widget of `glassmere-widgets` or of the application's own returns it from `WidgetKind::role`, or declares it in the `Semantics` of its `CustomWidget`. The roles that make a custom widget one that is pressed (`Button`, `Link`, `Checkbox`, `Radio`, `Tab`, `MenuButton`, `MenuItem` and `Option`) are listed in the documentation of `Role`.
3. `platform_role` in `crates/glassmere-winit/src/accessibility.rs` maps it to an AccessKit role. Its last arm is `debug_assert!(false, "no AccessKit role for ..")`, so a role without an arm fails a debug build and is a generic container in a release one. `set_actions` in the same file adds the AccessKit actions a role takes: click, set value, increment and decrement.
4. A role that is interactive and needs a name goes in the list in `tree/diagnostics.rs` that reports an unnamed control.
5. Tests: the tree in `Harness::snapshot_accessibility` (a test above the core), and the platform node in `crates/glassmere-winit/src/accessibility/tests.rs`. [Accessibility](accessibility.md) has the page to update.

For an action:

1. The variant in `Action`, with what it does and when a node refuses it.
2. `Context::action` (`tree/actions.rs`) checks that the node is attached and that no modal dialog covers it, and hands the action to `handle_action`, which asks `drag_action` (`tree/drag_input.rs`), `collection_action` (`tree/collection_input.rs`) and `control_action` (`tree/control_input.rs`) in turn. Each returns `Some(handled)` when the node is theirs and `None` otherwise. Put the arm in the one that owns the widget family. What an action does is what the matching pointer or key input does, so it goes through the same queue and the widget's message is sent in the next batch. An action nothing takes returns `false`.
3. The platform side, in `accessibility.rs`: `set_actions` adds the AccessKit action to the nodes that take it, and `action` maps the request to the `Action`. A request that maps to nothing returns `false`.
4. Tests: `Context::action` in `crates/glassmere-core/tests/`, as `custom_widget_number_actions.rs` does, and a platform test beside the others in `accessibility/tests.rs`.
5. Surface: `UPDATE_SNAPSHOTS=1 cargo test -p glassmere --test api` records the variant. A new variant of a `#[non_exhaustive]` enum is not a breaking change ([API stability](api-stability.md)).

## Decisions

Each record says why the code is the way it is. A change that goes against one should say so in its pull request.

### The view declares, the tree is retained, identity is the call site

- Context: a view is plain code that runs again, and focus, scroll offsets, editing history and animation clocks must survive it.
- Decision: `view` declares elements. `AppDriver::declare` or `Context::run` matches them against the retained tree by key within the parent and by kind. A widget without a name is identified by `WidgetKey::Site`, the source location of the `Ui` call and how many siblings declared from the same place before it. Every `Ui` method that declares is `#[track_caller]`. `Ui::keyed` names a widget in a loop.
- Consequence: a conditional widget does not shift the identity of the ones after it. A helper that declares widgets takes `#[track_caller]` too. A loop that inserts or reorders needs `keyed`. `track_caller` is part of the API snapshot, so dropping it shows in the diff. `crates/glassmere-core/tests/docs_architecture.rs` pins the behaviour.

### State changes only in `update`, as an answer to a message

- Context: `view` reads `&self`, and a widget is declared together with the message it sends.
- Decision: `App::update` is the one place that changes state. Input is queued against nodes between frames, and `AppDriver` resolves it into messages, delivers the batch to `update` with the answers of tasks and channels, and then declares at most once. What `update` asks of the framework goes through `Effects` and answers later with a message. `run_with` gives small programs an `Action<S>`, a closure over the state, as the message.
- Consequence: `Message` is `Clone`. A view never runs inside its own batch, so `Ui::request_redraw` is answered by the next frame. A test drives the same batches with `Harness::app`.

### The kernel names kinds for engines, and a widget states its own facts

- Context: every built-in widget had a variant of `Kind`, and each fact about it (its role, whether it takes focus, whether a click activates it, the room before its text, its hover fill, which keys it keeps) was a line in `tree/node.rs`, `tree/events.rs`, `tree/control_input.rs`, `tree/focus_input.rs`, `tree/paint.rs` or `ui/form.rs`. A new widget meant edits to the kernel, and a widget outside the core could not be added at all.
- Decision: `Kind::Widget` is the one kernel tag for a widget that can state its facts itself, through the `WidgetKind` hooks (`role`, `focus_stop`, `flags`, `lead`, `background`, `name` and the input hooks). A `Kind` of its own is for what the kernel lays out or runs: layout and structure, text leaves and editors, the engines whose state is on `Context`, the numeric track, the data grid's column sizer and `Kind::Custom`; [architecture](architecture.md#anatomy-of-a-built-in-widget) lists them with the reason for each. `crates/glassmere-core/tests/widget_seam.rs` is the proof: a switch written outside the crate's sources, on `Kind::Widget`, is painted, focused, activated and described as the real one is, and a slider on `Kind::Slider` needs no `Kind` or `Control` edit either.
- Consequence: a widget on the seam adds no `Kind` or `Control` variant and no line to the kernel. A role carries behaviour: a pressed role makes a `Kind::Widget` activatable and `Role::Radio` puts it in its parent's radio set. The identity of a `Kind::Widget` node includes the Rust type of its widget, so a widget of another type under one key replaces the node, with none of its hover or focus, and two widgets of the same type under one key, whatever their values, are one node. The kernel module is hidden and not stable ([API stability](api-stability.md)); [MIGRATION](../MIGRATION.md#17-the-hidden-kernel-and-the-built-in-widgets-on-kindwidget) is for a widget written against a pre-release of 0.2.

### One crate holds unsafe code

- Context: a few Windows calls cannot be written safely: a window procedure for the snap layouts, the registry, the menu bar.
- Decision: the root `Cargo.toml` sets `unsafe_code = "forbid"` for the workspace, and crates inherit it with `[lints] workspace = true`. `glassmere-win32` opts out, denies `clippy::undocumented_unsafe_blocks`, and is empty off Windows. `glassmere-allocations` also opts out, for the counting allocator in its test; its library forbids unsafe. `examples/embedded-firmware` has an `unsafe` bump allocator, so it keeps its own lint table.
- Consequence: new unsafe code goes in `glassmere-win32` with a `// SAFETY:` comment. The crates that keep their own lint tables (`glassmere-win32`, `glassmere-allocations`, `examples/embedded-firmware`) are copied by hand when the clippy list changes ([CONTRIBUTING](../CONTRIBUTING.md#lints)).

### The CPU and the GPU renderer draw the same scene

- Context: the scene is the only thing a renderer sees. The desktop host paints with the CPU renderer until a window needs the wgpu one, and for good when no adapter works; the CPU renderer is also the one the headless tests use, and the embedded renderer draws a subset.
- Decision: both desktop renderers draw every primitive except `Custom`, a hole that only the wgpu renderer fills. They blend in linear light and report damage the same way. `crates/glassmere-render-cpu/tests/compare_gpu.rs` renders scenes with both and bounds the difference. Its scenes have no rich text and no `Custom`, as [renderers](renderers.md) says. `damage.rs` compares incremental and full frames byte for byte.
- Consequence: a new primitive is added to both, or the skip is written in [renderers](renderers.md) and the embedded table. The GPU comparisons are `#[ignore]`d because they need an adapter. The `gpu` job in CI runs them on a software driver and is not required.

### Nothing needs nightly Rust

- Context: the framework builds on stable Rust and on its minimum version, 1.92 (`rust-version` in the root `Cargo.toml`). Every toolchain step in `.github/workflows/` is `stable` or `1.92`.
- Decision: no check, tool or feature is added that needs a nightly toolchain. The public API is recorded by a test that reads the crates' sources with `syn`, follows `pub mod` and `pub use` from each root, and compares the result with `crates/glassmere/tests/snapshots/public-api.snap`.
- Consequence: a change to a public signature shows as a diff in that file, accepted with `UPDATE_SNAPSHOTS=1 cargo test -p glassmere --test api`. A macro of the workspace that generates public items needs an expander in `crates/glassmere/tests/api.rs`, which has one each for `setter!`, `from_text!`, `number_arg!` and `bitflags!`. See [API stability](api-stability.md).

### A misuse panics in debug and recovers in release

- Context: a duplicate key, a popover with no anchor or a grid column without a positive width makes a view wrong on every frame, and an application in use should not crash on it.
- Decision: `Ui::misuse` and the `Context` check assert on `misuse_panics`, which is `cfg!(debug_assertions)`. In release they leave out what was misused, keep the rest of the view and record a `DiagnosticKind::Misuse` diagnostic, even with the other checks off.
- Consequence: each misuse path is tested in both modes, with `set_misuse_panics` in the core's unit tests and `misuse_reported` in `crates/glassmere-core/tests/support`. CI runs `cargo test --release` for the core, the widgets and the other crates that branch on debug assertions in the `release-tests` job, which builds the profile without optimization: the assertions are what differ, and an optimized build of the tests takes about ten times as long. The list of what is checked is in [API stability](api-stability.md#what-the-compiler-already-checks).
