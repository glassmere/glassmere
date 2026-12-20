# Migrating from 0.1 to 0.2

Before 1.0 a breaking change raises the minor version, so what had to change did so in 0.2. Sections 1 to 3 are changes that let a later release add variants and fields without breaking you.

This guide lists every breaking change with the edit that fixes each. It was built from the changelog and from a diff of the public API snapshot (`crates/glassmere/tests/snapshots/public-api.snap`) between 0.1.9 and 0.2: every item that diff removes, every signature or type it changes, every field it adds to a struct built with a literal, every `#[non_exhaustive]` it adds and the one `Copy` it removes is in the sections below. Every "after" snippet is compiled by the workspace (`book/snippets/tests/migration.rs`). What 0.2 adds is in the [changelog](CHANGELOG.md).

## Start here

```toml
[dependencies]
glassmere = "0.2"
```

- **Rust 1.92 or newer.** 0.1.9 needed 1.90. The native menu, file dialog and tray crates raised it.
- **wgpu 30.** It is part of the public API through `AppOptions::gpu`, `CustomDraw` and the renderer. An application that draws with wgpu itself needs wgpu 30 too, and with it whatever changed in wgpu between your version and that one. Most applications use `glassmere::render::wgpu` and need nothing else.
- **`syntax`, `fluent` and `regex` are no longer on by default.** An application that highlights code, reads Fluent catalogs or searches with regular expressions names them in its manifest; see [section 9](#9-three-features-are-no-longer-on-by-default).

Then `cargo check` and look the compiler's message up in this table.

| The compiler says | Section |
| --- | --- |
| `non-exhaustive patterns: ... not covered` on a `match` | [1](#1-match-on-an-enum-needs-a-_-arm) |
| `missing field ... in initializer of ...` (or `missing fields ...`) | [2](#2-struct-literals-end-with-default) |
| `cannot create non-exhaustive struct using struct expression`, or `..` required with struct marked as non-exhaustive | [3](#3-structs-the-framework-fills-in-cannot-be-built) |
| `mismatched types`, expected `Box<...>` (or `Option<Box<...>>`) on a `Style` field | [4](#4-style-keeps-its-rare-fields-in-a-box) |
| `unresolved import ... LineCap` / `no method named dashed`, `with_cap`; `mismatched types`, expected `Fill`, found `Color` | [5](#5-strokes-say-how-they-are-drawn) |
| `no method named rope` / `state_mut`, or `no field changed` on `RichEditorResponse` | [6](#6-removed) |
| `unresolved import glassmere::syntax` or `glassmere::fluent`, or `could not find syntax in glassmere`, with a note that the item is gated behind a feature | [9](#9-three-features-are-no-longer-on-by-default) |
| `no method named switch` (or `radio`, `progress`, `spinner`, `collapsible`, `checkbox`, `slider`, `range_slider`, `color_picker`, `color_button`, `calendar`, `date_picker`, `date_input`, `time_input`) `found for mutable reference &mut Ui`, with a note that `UiWidgets` is implemented but not in scope | [10](#10-widgets-are-methods-of-uiwidgets) |
| `expected value, found struct variant Event::PointerDown` (or `PointerUp`, `PointerMoved`, `Scroll`), `no variant named PointerDownWithShift`, ``missing field `modifiers` in initializer of `Event` ``, `expected unit struct, unit variant or constant, found struct variant`, or `expected tuple struct or tuple variant, found struct variant UiEvent::PointerDown` | [12](#12-pointer-events-carry-the-button-and-the-modifiers) |
| `mismatched types`, expected `Box<dyn Error>`, found `RunError`, or expected `String`, found `CoreError`, `ImageError` or `IcuError` | [11](#11-fallible-calls-return-error-types) |
| `mismatched types`, expected `Arc<str>`, found `String` (or `&str`) on `FontFamily::Named`, or expected `String`, found `Arc<str>`; ``can't compare `Arc<str>` with `str` `` on `name == "Inter"`; ``use of unstable library feature `str_as_str` `` on `name.as_str()` | [13](#13-a-named-font-family-is-an-arcstr) |
| `this method takes 1 argument but 9 arguments were supplied` on `render_cached` | [14](#14-render_cached-takes-a-renderframe) |
| `no field export_path on type InspectorModel`, or `field nodes of struct InspectorModel is private` | [15](#15-the-inspectors-model-keeps-its-node-list-private) |
| ``variant `Event::KeyDown` has no field named `shift` ``, ``variant `KeyDown` does not have a field named `shift` ``, or ``missing field `modifiers` in initializer of `Event` `` on a `KeyDown` | [16](#16-keydown-carries-the-modifiers) |
| ``variant `UiEvent::Key` has no field named `shift` ``, ``variant `glassmere::UiEvent::Key` does not have a field named `shift` ``, ``missing field `modifiers` in initializer of `UiEvent` ``, or ``pattern does not mention field `modifiers` `` on a `UiEvent::Key` | [16](#16-keydown-carries-the-modifiers) |
| ``no variant, associated function, or constant named `Progress` found for enum `Kind` `` (or `Spinner`, `Checkbox`, `Calendar`, `Switch`, `Radio`, `Disclosure`, `DockHandle`) | [17](#17-the-hidden-kernel-and-the-built-in-widgets-on-kindwidget) |
| ``unresolved import `glassmere::Key::F2` `` (or a glob import of `Key::*` and ``cannot find value `F2` in this scope``), or `mismatched types`, expected `&Key`, found `Key` on a `Key::F2` arm, or the warnings ``unreachable pattern`` and ``variable `F2` should have a snake case name`` on a bare `F2` arm after `use glassmere::Key::*;` | [18](#18-keyf2-is-a-constant-not-a-variant) |
| Nothing: a test or a screenshot differs | [7](#7-behaviour-that-changed-without-an-error) |

## 1. `match` on an enum needs a `_` arm

Most public enums are now `#[non_exhaustive]`, so that a later release can add a variant without breaking your `match`.

```rust
fn describe(role: Role) -> &'static str {
    match role {
        Role::Button => "a button",
        // A variant can be added in any release, so a match on a
        // `#[non_exhaustive]` enum needs an arm for the rest.
        _ => "something else",
    }
}
```

The enums affected, by crate:

- **`glassmere` (core):** `Action`, `Align`, `BlockKind`, `CaretMovement`, `CellEditor`, `CellValue`, `DateStyle`, `DiagnosticKind`, `DockAction`, `DockArea`, `DockNode`, `DockPlace`, `DockTarget`, `DockZone`, `DragOutcome`, `DragPayload`, `DropKind`, `Easing`, `EditorCommand`, `Event`, `FileKind`, `FindEdit`, `GridMsg`, `ImageFit`, `ImageSource`, `ImageTint`, `Justify`, `Key`, `Length`, `Mark`, `MenuEntry`, `ModelError`, `PropertyMsg`, `Repeat`, `RichMotion`, `RichOp`, `Role`, `Severity`, `ShortcutKey`, `StateKind`, `TextEdit`, `TextMove`, `TextOp`, `ToastKind`, `TouchPhase`, `Track`, `TrackSize`, `UiEvent`, `WindowCommand`.
- **`glassmere-scene`:** `FontFamily`, `Primitive`, `Segment`, `TextWrap`. A renderer of your own needs a `_` arm in its `match` on `Primitive`; draw nothing for a primitive you do not know.
- **`glassmere-winit`:** `DirectionChoice`, `GpuMemoryPolicy`, `GraphicsBackend`, `Placement`, `ThemeChoice`.
- **`glassmere-devtools`:** `InspectorMsg`, `Tab`.

These enums stay exhaustive, and gain a variant only in a minor version: `Axis`, `Cursor`, `Direction`, `Granularity`, `Live`, `MessageArg`, `Motion`, `ResizeEdge`, `RichGranularity`, `SortDirection`, `SwipeDirection`, `TextDecoration`, `TextOverflow`, `TooltipPlacement` and `Weekday` in `glassmere` (core), `Affinity` and `TextAlign` in `glassmere-scene`, `ImageFilter` in `glassmere-embedded` and `Value` in `glassmere-markup`. [API stability](docs/api-stability.md#what-a-release-can-add) says what each kind of type promises.

## 2. Struct literals end with `..Default`

Several structs you build by hand gained fields. A literal that names every field stops compiling; one that ends with the defaults does not, and keeps compiling the next time a field is added. Write them that way:

```rust
AppOptions {
    title: "My app".into(),
    ..AppOptions::default()
}

Semantics {
    role: Role::Image,
    label: "Chart".into(),
    ..Semantics::default()
}

TextStyle {
    font_size: 14.0,
    ..TextStyle::default()
}
```

| Struct | New fields |
| --- | --- |
| `AppOptions` | `min_size`, `max_size`, `pressable_cursor`, `stylesheet_text`, `follow_system_text_size`, `fonts`, `single_instance`, `window_state`, `zoom_keys` |
| `GraphicsOptions` | `power_preference`, `present_mode` |
| `NumberOptions` | `field_style`, `stepper_style`, `steppers` |
| `VirtualListOptions` | `fill` |
| `Semantics` | `switch`, `checked`, `selected`, `expanded`, `read_only`, `busy`, `placeholder` |
| `TextStyle` | `align`, `line_height`, `letter_spacing` |
| `Style` | `align_content`, `basis`, `blocks_pointer`, `border`, `border_color`, `border_sides`, `cursor`, `focus_ring`, `focusable`, `hidden`, `letter_spacing`, `line_height`, `margin`, `margin_auto`, `offset_end`, `padding_sides`, `reverse`, `text_align`, `text_decoration`, `text_overflow`, `unclipped`, `wrap_items`, `z_index` |
| `Command`, `MenuItem` | `checked`, `icon` |
| `Tab`, `TreeItem` | `icon` |
| `CustomWidget` | `hole` |
| `Theme` | `success`, `warning`, `danger`, `popup_border`, `shadow` (end with `..Theme::dark()` or `..Theme::light()`) |
| `Stroke` | `join`, `miter_limit`, `cap`, `dash` (see [5](#5-strokes-say-how-they-are-drawn)) |

`Stroke`, `DialogOptions`, `Command`, `MenuItem`, `Tab` and `TreeItem` now implement `Default`, so they can end this way too. `examples/dial-widget` shows a widget crate that does.

## 3. Structs the framework fills in cannot be built

Structs the framework fills in and the application only reads are now `#[non_exhaustive]`. Reading their fields is unchanged. What stops working is building one yourself with a struct literal, and naming every field in a pattern without `..`:

```rust
let FrameStats { frame, .. } = stats;   // the `..` is now required
```

You will meet this in a custom host, a test that fakes what a host reports, or a tool that reads the inspector's records. The structs are:

- **`glassmere`:** `CollectionInfo`, `DockLayoutError`, `DragInfo`, `FrameDiagnostic`, `FrameStats`, `GestureResponse`, `GraphNode`, `MemoryReport`, `NodeDetails`, `NodeSnapshot`, `Pen`, `ResolvedText`, `RichEditorResponse`, `StyleSheetError`, `Swipe`, `WidgetInput`.
- **Renderers:** `CustomDraw`, `DriverMemory`, `GpuPassTime`, `GpuProfile`, `MemoryStats` and `RenderStats` in `glassmere-render-wgpu`; `CpuStats` in `glassmere-render-cpu`.
- **Tooling:** `EventRecord`, `FrameRecord`, `InspectedNode`, `InspectorResponse` and `LayerRow` in `glassmere-devtools`; `FluentError` in `glassmere-fluent`.
- **Parsers:** `MarkupError` in `glassmere-markup`; `SvgPathError` in `glassmere-scene`.

To test code that takes one of these, get it from `glassmere-testing`'s `Harness` (`Harness::stats` gives a `FrameStats`, and `Harness::context().snapshots()` the `NodeSnapshot`s) rather than constructing it.

## 4. `Style` keeps its rare fields in a box

`Style::transition`, `layout_transition`, `enter`, `exit`, `animation` and `background_image` are `Option<Box<_>>`, so a node that sets none of them carries a pointer for each. `Style` went from 768 bytes in 0.1.9 to 552, as measured on x86-64 Linux, and a test keeps it at 560 or less.

The setters and the stylesheet are unchanged, and are what almost all code uses. Only code that assigns the fields directly changes:

```rust
// The setter is unchanged:
let by_setter = Style::default().transition(Transition::new(150));

// Assigning the field wraps the value in a box:
let by_field = Style {
    transition: Some(Box::new(Transition::new(150))),
    ..Style::default()
};
```

## 5. Strokes say how they are drawn

How a path is stroked moved from the `Path` to the `Stroke`, and a path can now also be filled with a gradient, dashed with an offset and stroked with a miter limit. `Stroke` gained `join`, `miter_limit`, `cap` and `dash`, and is no longer `Copy`, because its dash pattern is a `Vec`. `Primitive::Path`'s `fill` is an `Option<Fill>` (a brush and a fill rule), which a colour converts into.

```rust
// 0.1.9: path.with_cap(LineCap::Round).with_join(LineJoin::Round).dashed(&[6.0, 4.0], 0.0)
Primitive::Path {
    path,
    // `fill` holds a brush and a rule; a colour converts into one.
    fill: Some(color.into()),
    stroke: Some(Stroke {
        width: 3.0,
        color,
        cap: Cap::Round,
        join: Join::Round,
        dash: Some(Dash::new([6.0, 4.0])),
        ..Stroke::default()
    }),
}
```

| 0.1.9 | 0.2 |
| --- | --- |
| `Path::with_cap(LineCap::Round)`, `Path::cap()` | `Stroke { cap: Cap::Round, .. }` |
| `Path::with_join(LineJoin::Bevel)`, `Path::join()` | `Stroke { join: Join::Bevel, .. }` |
| `Path::dashed(&[6.0, 4.0], 0.0)` | `Stroke { dash: Some(Dash::new([6.0, 4.0])), .. }`, with the `offset` field of `Dash` for the phase |
| `LineCap`, `LineJoin` | `Cap`, `Join` |
| `fill: Some(color)` | `fill: Some(color.into())` |
| a `Stroke` copied by value | `.clone()` |

`examples/paths.rs` shows joins, caps, dashes, both fill rules and gradient fills. The embedded renderer draws caps and joins, but not dashes.

## 6. Removed

Both were deprecated in 0.1.1; the deprecation note on `TextDocument::rope` said it would go in 0.2. The path methods that went are in the section above.

```rust
// `TextDocument::rope` exposed the ropey type. The document answers for its own text:
let all: String = document.text();
let first: String = document.line(0);
let length: usize = document.len_chars();

// `Harness::state_mut` is `Harness::app_mut`.
let app = harness.app_mut();
```

`GridState::cursor` and `GridState::scroll_x` are gone as well: nothing read or wrote them, so delete any assignment to them. `RichEditorResponse::changed` and `selection_changed` are gone too. `Ui::rich_editor` never set them, so they were always false. You apply each `RichOp` in `update`, so read the document there. `link_at_cursor` is unchanged.

`glassmere_win32::CaptionEvent` and `Caption::take` are gone. `Caption::take_input` reports the same events as `CaptionInput`, and the presses besides; a `match` on it needs a `_` arm. `hot::active` is gone too. To know whether the development runner started the process, see whether the variable named by `hot::STATE_ENV` is set.

With the `diagnostics` feature, `GLASSMERE_MEMORY_PROFILE`, `GLASSMERE_FRAME_LATENCY` and `GLASSMERE_BINDING_LIMIT` are no longer read. Set `GraphicsOptions::memory_policy`, `maximum_frame_latency` and `max_resource_bindings` in `AppOptions::graphics` instead. `GLASSMERE_MEMORY_TRACE` stays.

`TreeModel`, `TreeItem`, `Command`, `Tab`, `Menu`, `MenuItem` and `MenuEntry` are no longer `UnwindSafe` and `RefUnwindSafe`, since each can hold an `Icon`. Code that carries one across `std::panic::catch_unwind` wraps it in `AssertUnwindSafe`.

## 7. Behaviour that changed without an error

These compile unchanged. Look at them when a test, a snapshot or a screenshot differs.

- **A newer `Effects::spawn` job supersedes the older one under the same key whatever types they send.** Only jobs that sent the same type did. Code that ran two jobs of different result types under one key and wanted both results must give them different keys.
- **Task keys belong to the `Effects` they are used on.** A component's `effects.map(..)` has keys of its own, so `spawn`, `cancel` and `running` in it no longer reach a job the parent or a sibling started under the same key. A parent that cancelled or checked a component's job through its own `effects` must do it through `effects.map(Msg::Child)`, the same function it forwards with. Components that share one closure, such as the rows of a list wrapped as `move |message| Msg::Row(id, message)`, still share their keys; put the row in the key.
- **`TaskSender::send` and `send_blocking` fail once the job was cancelled or superseded.** They queued the value, which was then dropped. A job that unwrapped the result of a send after being cancelled now panics there; look at `out.cancelled()`, or stop when a send fails.
- **`RichDocument::insert_text("")` with nothing selected is not an edit.** It no longer adds an undo step, drops the redo steps or advances `revision()`.
- **`Ui::data_grid` checks `VirtualListOptions::height` as the other collections do.** A height of 0, a negative one or NaN is a misuse (a panic in a debug build). Give it a finite positive height, or `.filling()`.
- **`TextDocument` lines end at `\n` only.** U+000B, U+000C, U+0085, U+2028 and U+2029 are ordinary characters inside a line in every method of the document; `len_lines` used to count them.
- **`DockLayout::apply` returns false when a `Raise` or a `FloatRect` changes nothing.** If you save or redraw on true, expect fewer calls.
- **Markup node keys changed.** `gm0` is now `{file}:{line}:{col}/gm0`, and an element with `key` is `{name}~gm{id}`; a test that finds markup nodes by key needs the new ones, and widget state kept under the old keys is lost once. `key` now follows an item through a reorder.
- **`glassmere_designer::edit::set_text` and `Msg::Text` take the text as written in the file** (escapes included), not the literal text. Pass `Text::raw`, or escape `\`, `"` and newline yourself.
- **`MonospaceMeasurer` moves a right-to-left block only when it wraps.** A test of the old shift needs `TextWrap::Word`.
- **A regular expression in the find bar needs the `regex` feature**, which is no longer on by default. Without it the application compiles, a search that asks for a regular expression finds nothing, and `FindState::error` says that the feature is off. See [section 9](#9-three-features-are-no-longer-on-by-default).
- **The inspector is off in a release build.** `AppOptions::devtools` was on by default in every build, and is now on by default only in a debug build (one with debug assertions, which `cargo run` makes and `--release` does not). A release build no longer opens the inspector on F12 or with `GLASSMERE_INSPECT`, and no longer records input events for it. Set `devtools: true` to have it there, to read the frame times of a release build for instance. An application that sets the field already sees no change.
- **A lone `/` in a dock layout's text is an error.** `DockLayout::parse` used to treat it as a comment and drop the rest of the line. Only `//` starts a comment, and a stray `/` now fails with the line it is on.
- **A stylesheet's `shadow: x y blur ...` reads `blur` as CSS's `box-shadow` does**, as the blur radius, which is twice the standard deviation that `Shadow::blur` holds. A value copied from CSS now looks as it does in a browser; one written for 0.1.9 draws twice as sharp, so double it to keep the old look.
- **A slider's and a range slider's caption shows as many decimals as the step has.** "Volume: 50" for a step of 1 and "Opacity: 0.35" for 0.05, where it always showed two ("Volume: 50.00"). A test that reads the caption needs the new text; the accessible value is unchanged.

- **The focus ring follows how focus was given.** A widget that takes no typed text shows its ring after a key that did something (Tab, an arrow key) and not after a press (a click or a touch), as in a browser. A text field always shows it, and so does a window before the first press. A test that clicks and then looks for a ring in the scene sees none, and `Action::Focus` does not bring the ring back after a click: press a key that does something, such as Tab, or focus the widget with `Action::Focus` before any click.
- **A scroll container takes focus only while it scrolls.** One that fits its content, such as a pane that is only there for layout, no longer takes focus from a click on it, or on empty space inside it, and Tab no longer stops there. Code that focused such a view with `Action::Focus` now finds the action refused. One that overflows still takes focus, so that the arrow keys and Page Up and Page Down scroll the one you clicked.
- **The pointer over a scroll area is the arrow**, not a hand. A button with `Style::focusable(false)` keeps its hand.
- **A widget of your own with a pressed role is pressed like a button.** With the role `Checkbox`, `Radio`, `Tab`, `MenuButton`, `MenuItem` or `Option`, a click, Enter and Space now activate it; before, it was announced as such but reached by neither. If it handled Enter and Space itself in `on_event`, it now hears `UiEvent::Key` and then `UiEvent::Activate` for each press, and a widget that toggles on both toggles twice. Ask for the click instead, which is sent once. `PointerDown` and `PointerUp` are unchanged.

```rust
WidgetBuilder::new(|input: &WidgetInput| CustomWidget {
    size: Size::new(24.0, 24.0),
    semantics: Semantics {
        role: Role::Checkbox,
        label: "Notify me".into(),
        focusable: true,
        checked: Some(input.pressed),
        ..Semantics::default()
    },
    ..CustomWidget::default()
})
.on_click(toggle)
```

- **A switch is a switch to assistive technology.** `Ui::switch` is published to AccessKit with the role `Switch`, where it was `CheckBox`. `Role` is unchanged: a switch is still a `Role::Checkbox`, with `Semantics::switch` set.
- **A link is a link and a progress bar is a progress bar to assistive technology.** `Ui::link` is `Role::Link`, where it was `Role::Button`, and `Ui::progress` and `Ui::spinner` are `Role::ProgressBar`, where they were `Role::Status`. A test that finds a link as a `Button` or a progress bar as a `Status` needs the new role, and stored `snapshot_accessibility` text changes the same way. A widget of your own with `Role::Link` is pressed like one with `Button`.
- **A gradient whose start and end are the same point** paints its last stop on the GPU, as it already did on the CPU. The GPU used to paint the first.
- **The focus ring of a rounded node** is a stroked rounded outline inside its box, drawn over its fill. A node with a gradient or a translucent background no longer loses it while focused.
- **A refused edit in `Ui::data_grid` is painted in `theme.danger`**, with `theme.window` for the text, not in a fixed dark red.
- **The light theme's `track` is darker**, `#808fa5` where it was `#cbd5e1`, so that it is 3:1 on the window as `Theme::contrast_issues` now asks. Borders with no colour of their own, dividers, the groove of a slider or progress bar and an off switch are darker in a screenshot of the light theme. A theme that sets `track` itself is unchanged, but may now report it. The accent fill on the groove is about 1.7:1 in the light theme. A disabled slider, range slider or progress bar has `theme.control` for its groove.
- **`Theme::contrast_issues` checks eleven more pairs.** The focus ring on a popup and on a row, `success`, `warning` and `danger` on a popup (3:1), `danger` as error text on the window and on a surface, `text-muted` on a control, and `accent` on `selection`, `row` and `row-alternate` (3:1, for the bar that marks a selected row). A `token accent` that both themes share cannot hold the last three on both. A custom theme or stylesheet with `assert_eq!(theme.contrast_issues(), [])` in a test may now report them; adjust its tokens.
- **The caret of a single-line editor is in the colour of its text**, where it was always `theme.text`. It differs only where a style sets a `foreground`.
- **A press outside a popover dismisses it whatever it lands on.** A press on a text input, slider, divider, dock handle, list row, scroll bar, text area or rich editor used to be taken by that widget and left the popover open; it now calls `on_open(false)` as a press on a label did. A test that pressed such a widget with a popover open and expected it to stay open must press inside the popover.
- **A command or shortcut declared outside a modal dialog does not fire while the dialog is open.** That includes a Quit of the native menu or the tray, and a window command that toggles a command palette no longer closes it. Declare the command inside the dialog.
- **`password_with_reveal` styles its row, not the field.** The box-level fields of the style you pass (size limits, `margin`, `grow`, `shrink`, `basis`, `align_self`, `offset`, `opacity`, `hidden` and the rest of what places or shows a box) now go to the row that holds the field and the Show button, and the field keeps only its own look. A width or a margin you gave it used to apply to the field inside the row.
- **A press with Alt held is a press.** The winit host turned the primary button with Alt into `Event::Editor(EditorCommand::AddCursorAt)` and sent no press, so only a code editor reacted and a button, a field or an event area never heard it. The context adds the caret now, from `Event::PointerDown` with `modifiers.alt`, and any other widget gets the press as it does any other. A button activated by Alt and a click is the visible change; a handler that should ignore it checks `modifiers.alt`. A host of your own that sent `AddCursorAt` for it can send the press instead.
- **A widget of your own with `Role::Slider` and a `numeric` value hears `UiEvent::SetNumber`.** `Action::SetNumber`, `Increment` and `Decrement` from assistive technology returned false for it and reached nothing. Handle `UiEvent::SetNumber(number)` in `on_event`; the number is already inside `min..=max`, and for a step it is the declared value moved by `step`.
- **A check box, a radio button and a switch sit 6 px from the edge of their box, and a slider's track 10 px.** The default style of the three toggles is `Style::toggle()` (a padding of 6 and a height of at least 44), where it was `Style::button()` (a padding of 12): one with a short label is 44 px tall, not 46.4, and its box and its label start 6 px nearer the edge. A slider's track and thumb run 10 px in from either side of its box, where they ran 12. A test or a screenshot that measures them, or a layout that counted on the 12 px, needs the new numbers. `.style(Style::button())` on a check box or a radio button gives back the old size, and a style of your own is untouched.

## 8. Custom GPU drawing

If you register drawing with `AppOptions::gpu` and `Renderer::set_custom_draw`, two things changed. `CustomDraw` is `#[non_exhaustive]` (you only read it, so nothing to do), and it has a new `format` field with the format of the target, which a pipeline's colour target has to match. Stop guessing it. The new `Ui::gpu_view` declares the hole for you, with its size, its events and a fallback for the CPU renderer; see [renderers](docs/renderers.md#an-applications-own-drawing).

## 9. Three features are no longer on by default

`glassmere = "0.2"` turns on `desktop`, `derive` and `images`. In 0.1 it also turned on `syntax`, `fluent` and `regex`, which only some applications use: one with no code editor compiled a syntax highlighter and its grammars. Name the ones you use:

```toml
[dependencies]
glassmere = { version = "0.2", features = ["syntax", "fluent", "regex"] }
```

| You use | Feature | Without it |
| --- | --- | --- |
| `glassmere::syntax`, the highlighter of the code editor | `syntax` | A build error: `unresolved import glassmere::syntax` |
| `glassmere::fluent`, the Fluent catalogs | `fluent` | A build error: `unresolved import glassmere::fluent` |
| Regular expressions in the code editor's find bar | `regex` | No error: the search finds nothing and `FindState::error` says that the feature is off |

`tr!` comes with `derive` and still checks its keys against the catalog your manifest names; `fluent` is what reads the catalogs when the application runs. A dependency that already says `default-features = false` and lists its features is not affected.

## 10. Widgets are methods of `UiWidgets`

Most built-in widgets are now in their own crate, `glassmere-widgets`, where they are methods of the `UiWidgets` trait on `Ui`. Lists, the data grid, the text editors, tabs, split panes, the dock and the property grid stay methods of `Ui` itself and need no import. Bring the trait into scope where a view calls them:

```rust,ignore
use glassmere::UiWidgets;
```

`use glassmere::*;` brings it in too. The builders keep their paths through the facade (`glassmere::Switch`, `glassmere::Checkbox`, `glassmere::ColorPicker`). Code that depends on `glassmere-core` without the facade, such as firmware, adds `glassmere-widgets` beside it and imports `glassmere_widgets::UiWidgets`.

## 11. Fallible calls return error types

Every public function that can fail returns an error type of its crate, which implements `std::error::Error` and is `Send + Sync + 'static`. In 0.1 some returned a `String` or a `Box<dyn Error>`. The new enums are `#[non_exhaustive]`, so a `match` on one needs a `_` arm; a variant that wraps another error returns it from `Error::source`. `Display` prints the text 0.1 gave, with a short lead on the errors that wrap an error from another crate.

| Function | 0.1 error | 0.2 error |
| --- | --- | --- |
| `run`, `run_with` | `Box<dyn Error>` | `RunError` |
| `Renderer::render`, `Renderer::render_cached` (`RenderResult`) | `Box<dyn Error>` | `RenderError` |
| `glassmere::image::decode`, `glassmere::image::load`, `Loader::finished` | `String` | `ImageError` |
| `IcuFormat::new` | `String` | `IcuError` |
| `Style::set_property` | `String` | `CoreError::Property` |
| `TextDocument::find_all_regex` | `String` | `CoreError::Pattern` |
| `GridModel::set_cell` (a method you implement) | `String` | `CoreError::Cell` |

A `main` that returns `Box<dyn Error>` keeps working with `?`, but `run` can no longer be its last expression, because the types differ:

```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    run(AppOptions::default(), app)?;
    Ok(())
}
```

Where you read the message, call `to_string()`; where you wrote one, wrap it in the variant:

```rust
// `set_property` returned a `String`:
let message: String = Style::default().set_property("padding", "x").unwrap_err().to_string();

// `set_cell` is declared with `CoreError`:
fn set_cell(&mut self, row: usize, column: usize, value: CellValue) -> Result<(), CoreError> {
    Err(CoreError::Cell("This grid is read-only.".into()))
}
```

`GridState::refuse_edit` still takes the text, so pass it `error.to_string()`. The errors that already had a type are as they were: `StyleSheetError`, `DockLayoutError` and `FluentError`. `MarkupError` and `SvgPathError` are now `#[non_exhaustive]` structs: read `line`, `column` and `message` of the first and `offset` and `message` of the second as before, but a struct literal or a pattern without `..` no longer compiles outside their crate (see [3](#3-structs-the-framework-fills-in-cannot-be-built)). `SvgPathError` implements `core::error::Error`, so it is an error without `std` too, and a `ModelError` prints what is wrong instead of its variant. `Context::set_image_file` and `Context::set_watched_file` take the failure as text, which a host builds with `to_string()` from whatever failed, and are unchanged.

## 12. Pointer events carry the button and the modifiers

`Event::PointerMoved`, `PointerDown`, `PointerUp` and `Scroll`, and the `UiEvent`s an event area or a widget of your own hears, now carry the `Modifiers` held (Ctrl, Alt, Shift, super), and a press or release carries its `PointerButton` too. `Event::PointerDownWithShift` is gone: it is `PointerDown` with `modifiers.shift` set. Constructing them (a test, a host of your own) takes the new fields, or the shorthands for the primary button and no modifiers. Matching on them names the fields, and a handler that acts on a press or release names the button. `PointerButton` (`Primary`, `Secondary`, `Middle`, `Back`, `Forward`, `Other(n)`) is `#[non_exhaustive]`, so a `match` on it needs a `_` arm.

```rust
// 0.1.9: Event::PointerMoved(point), Event::PointerDown, Event::PointerUp,
// and Event::PointerDownWithShift for a press with Shift held.
let sent = vec![
    Event::pointer_moved(point),
    Event::pointer_down(),
    Event::PointerDown {
        button: PointerButton::Middle,
        modifiers: Modifiers {
            control: true,
            ..Modifiers::default()
        },
    },
    Event::pointer_up(),
];
// 0.1.9: UiEvent::PointerUp(at)
let clicked = match heard {
    // Name the button, or a middle click counts as a click too.
    UiEvent::PointerUp {
        position,
        button: PointerButton::Primary,
        ..
    } => Some(position),
    _ => None,
};
```

Nothing but the primary button presses, focuses or clicks a widget, as before. What changed is who hears the others: the winit host now sends the middle button, Back, Forward and the secondary button as presses and releases that reach event areas and widgets of your own (`Event::ContextMenu` follows the secondary release as it did). A handler that matched `PointerDown { .. }` or `PointerUp { .. }` without a button now reacts to a middle click, so give it `button: PointerButton::Primary`. `Event::Scroll { delta_x, delta_y }` is `Event::scroll(delta_x, delta_y)` or takes a `modifiers` field. `Harness::click_with(id, button, modifiers)` clicks with a button and modifiers in a test.

## 13. A named font family is an `Arc<str>`

`FontFamily::Named` holds an `Arc<str>` where 0.1 had a `String`. Every element resolves its text properties from its parent's on each declaration, and a name that is shared costs a reference count there, where a `String` was allocated and copied for each element. `FontFamily::Named("Inter".into())`, `font-family: "Inter"` in a stylesheet and the `Theme::font_family` you copy from a theme compile as before. A name you build with `String::from`, `to_owned` or `format!` needs `.into()`, and one you read from a `match` is an `Arc<str>`: it is used where a `&str` is wanted as it was, and `to_string()` makes the `String` that you stored. An `Arc<str>` has no `as_str` and no comparison with `str`, so `name == "Inter"` and `name.as_str()` do not compile: write `&**name == "Inter"`.

```rust
// 0.1.9: FontFamily::Named(name.to_owned())
let family = FontFamily::Named(name.into());
// 0.1.9: FontFamily::Named(name) => name.clone()
let shown = match &family {
    FontFamily::Named(name) => name.to_string(),
    _ => String::from("a generic family"),
};
// 0.1.9: matches!(&family, FontFamily::Named(name) if name == "Inter")
let is_inter = matches!(&family, FontFamily::Named(name) if &**name == "Inter");
```

## 14. `render_cached` takes a `RenderFrame`

`Renderer::render_cached` had nine arguments, one of them a `bool` that is easy to pass wrongly. It takes one `RenderFrame` now: `RenderFrame::new` takes the device, queue, target, its size and scale, the scene and the clear colour, which are what `Renderer::render` takes and still takes, and the two fields it leaves out are set after it. `scene_changed` is `true` and `damage` is empty until you set them, which is what `render` draws with. `RenderFrame` is `#[non_exhaustive]`, so a later release can add a field without breaking the call.

```rust
// 0.1.9: renderer.render_cached(device, queue, target, [800, 600], 1.0,
//            scene, Color::WHITE, !exposed_only, damage)
let mut frame = RenderFrame::new(device, queue, target, [800, 600], 1.0, scene, Color::WHITE);
frame.scene_changed = !exposed_only;
frame.damage = damage;
renderer.render_cached(frame)
```

`scene_changed` is the old `scene_changed` argument: `false` only when no primitive of the scene changed since the previous successful call. A call of `render` is `render_cached` with the defaults, and has the signature it had.

## 15. The inspector's model keeps its node list private

`InspectorModel::nodes` is read through `InspectorModel::nodes()`, so that nothing can change the list out of step with the lookup behind `InspectorModel::node`. `InspectorModel::export_path`, a `String` that began with `failed: ` when the export failed, is `InspectorModel::export`, an `Option<ExportStatus>`: `Written(PathBuf)` or `Failed(String)`. A host or a test that reads or sets either changes; the inspector itself does not.

```rust
// 0.1.9: model.nodes.len() and model.export_path = Some("failed: disk full".into())
let count = model.nodes().len();
model.export = Some(ExportStatus::Failed("disk full".into()));
```

## 16. `KeyDown` carries the modifiers

`Event::KeyDown` has a `modifiers: Modifiers` where it had `shift: bool`, so a key press says whether Ctrl, Alt and the super key are held as well as Shift, as the pointer events do ([section 12](#12-pointer-events-carry-the-button-and-the-modifiers)). A host or a test that builds the event names it, and a `match` that read `shift` reads `modifiers.shift`. `Harness::press` and `press_shift` are as they were.

```rust
// 0.1.9: Event::KeyDown { key: Key::Tab, shift: true, repeat: false }
let sent = Event::KeyDown {
    key: Key::Tab,
    modifiers: Modifiers {
        shift: true,
        ..Modifiers::default()
    },
    repeat: false,
};
// 0.1.9: Event::KeyDown { shift, .. } => *shift
let shifted = matches!(event, Event::KeyDown { modifiers, .. } if modifiers.shift);
```

`UiEvent::Key`, which an event area or a widget of your own hears, has the same change: a `modifiers: Modifiers` where it had `shift: bool`, so it says whether Ctrl, Alt and the super key are held as well as Shift. The compiler says ``variant `glassmere::UiEvent::Key` does not have a field named `shift` `` and ``pattern does not mention field `modifiers` `` on a pattern, and ``variant `UiEvent::Key` has no field named `shift` `` and ``missing field `modifiers` in initializer of `UiEvent` `` on a value; a test that builds the event is where you meet them. A `match` that read `shift` reads `modifiers.shift`.

```rust
// 0.1.9: UiEvent::Key { key: Key::Tab, shift: true }
let heard = UiEvent::Key {
    key: Key::Tab,
    modifiers: Modifiers {
        shift: true,
        ..Modifiers::default()
    },
};
// 0.1.9: UiEvent::Key { shift, .. } => *shift
let shifted = matches!(event, UiEvent::Key { modifiers, .. } if modifiers.shift);
```

## 17. The hidden kernel and the built-in widgets on `Kind::Widget`

`glassmere_core::kernel` is a hidden module that `glassmere-widgets` is built on. It is not part of the stable API ([API stability](docs/api-stability.md)), an application does not use it, and 0.1.9 did not have it. Only code that builds its own widgets on it is affected, and only if it was written against a pre-release of 0.2.

Eight variants of `Kind` are gone: `Progress`, `Spinner`, `Checkbox`, `Calendar`, `Switch`, `Radio`, `Disclosure` and `DockHandle`. The built-in widgets that were them declare `Kind::Widget`, and the kernel asks the widget for what it read from the variant. `Kind::Divider` is left and names only the data grid's column sizer: a split pane's divider declares `Kind::Widget` too. A widget of your own that was declared on one of the variants does the same, with the widget in `Element::control` when the element is pushed (a control set afterwards with `set_control` is not seen by the look-up that builds the `Response`, which then reports no hover, press or focus), and says what the variant said through its `WidgetKind`:

- `role` is what it is to assistive technology: a progress bar and a spinner are `Role::ProgressBar`, a switch and a check box `Role::Checkbox`, a radio button `Role::Radio`. It also decides what the kernel does with the node, see below.
- `name` is new: the string the inspector and the text dumps of the harness show for its node. The default is `"Widget"`, where the variant showed its own name, such as `"Switch"`.
- `focus_stop` makes it a stop of the Tab order, as the variant did.
- `flags` is new, a `WidgetFlags`, none by default. `TEXT_LEAF`: its text is measured and placed as a label's. `TAKES_VALUE`: a `form_field` around it gives it the field's label, help and error. `SWITCH`: assistive technology is told it is a switch and not a plain check box. `HANDLE`: it is dragged with the pointer or the arrow keys.
- `lead` is new: the room before its text, for what the widget draws there. The default is the room of its icon, or none.
- `background` is new: what fills its box in the state it is in. The default is none, and a background in its style replaces it.
- `expanded` says whether what it opens is open, for a widget that opens something. `press`, `drag`, `key` and `take_number` answer input, as below.

| It was | It says |
| --- | --- |
| `Kind::Progress`, `Kind::Spinner` | `name`, `role` `ProgressBar`; the progress bar also `background`, the theme's `track` (its `control` colour while it is disabled) |
| `Kind::Checkbox` | `name`, `role` `Checkbox`, `checked`, `focus_stop`, `flags` `TEXT_LEAF` and `TAKES_VALUE`, `lead` (the box and its gap) |
| `Kind::Switch` | the same, with `SWITCH` added to `flags` and the room of its track and its gap as `lead` |
| `Kind::Radio` | `name`, `role` `Radio`, `selected` (whether it is the chosen one of its set), `focus_stop`, `flags` `TEXT_LEAF` and `TAKES_VALUE`, `lead` (the ring and its gap) |
| `Kind::Disclosure`, the header of a collapsible section | `name` `"Disclosure"`, `role` `Button`, `focus_stop`, `flags` `TEXT_LEAF`, `lead` (the chevron and its gap), `expanded`, `key`, and `background`: the theme's hover and press colours, none while it is disabled |
| `Kind::Calendar`, the grid of days of a calendar and of a date picker's popup | `name` `"Calendar"`, `focus_stop` (the Tab stop the variant was; its `takes_focus` still leaves the keyboard with a date picker's field), `flags` `TAKES_VALUE` and `key`; its role stays `Grid` |
| `Kind::DockHandle`, and the split pane's `Kind::Divider` | `name`, `focus_stop`, `flags` `HANDLE`, `background` (the theme's `accent` while it is pressed, half way from its `track` to it while hovered, else its `track`), `press`, `drag` and `key`; the divider also `take_number` |

What the kernel does for a `Kind::Widget` follows from those answers, and some of it a widget of your own could not have before:

- **A pressed role is activatable.** A widget whose `role` is pressed (`Button`, `Link`, `Checkbox`, `Radio`, `Tab`, `MenuButton`, `MenuItem` or `Option`) is clicked like a button, answers the accessibility `Activate` action and sends its handler's message: the role is enough for that, as it is for a `CustomWidget`. Enter and Space activate it too, but only once it is a Tab stop (`focus_stop`), because a node that cannot hold the keyboard never hears them.
- **`Role::Radio` joins the radio set of its parent.** The radio buttons of a set are the `Kind::Widget` nodes of one parent whose `role` is `Role::Radio`: Tab stops at the selected one only, the one whose `selected` is `Some(true)` (at the first enabled one while none is selected), and the arrow keys select and focus the previous or next enabled one. A widget of your own with that role takes part in it, which it could not before.
- **A key goes to the `key` hook.** The kernel offers a key to the `key` hook of every focused `Kind::Widget` node, where it offered it only to the kinds it listed, `Kind::Calendar` among them. A section header's arrow keys are its own hook now: Right opens a closed section and Left closes an open one, whichever way the text runs, by clicking its own node with `InputCx::click`. A widget that wants arrow keys to toggle it does the same.
- **`Expand` and `Collapse` click it.** The accessibility actions act on a `Kind::Widget` whose `expanded` is `Some` and whose `role` is pressed: they click it when that changes what it shows.
- **A handle is dragged.** With `HANDLE`, the kernel gives the pointer the widget captured to its `drag`, a finger on it drags where it would pan, and an arrow key is its own and does not move the focus. The kernel asks `take_number` of every `Kind::Widget` when assistive technology sets a number.
- **Identity includes the type of the widget.** Two widgets of different types under one key are different nodes, with none of the old one's hover or focus, and two of the same type under one key are one node, whatever their values. `Ui::node_under` goes by kind alone: a path that named `Kind::Calendar` names `Kind::Widget` now, and finds a widget of any type under the key.

A progress bar only draws. It says its `role`, its `name` and what fills its box:

```rust
// Before: ..Element::new(key, Kind::Progress), and the kernel painted the track
ui.push(Element {
    enabled: ui.enabled,
    control: Control::Widget(Box::new(Meter)),
    ..Element::new(key, Kind::Widget)
});

impl WidgetKind for Meter {
    fn name(&self) -> &'static str {
        "Meter"
    }
    fn role(&self) -> Option<Role> {
        Some(Role::ProgressBar)
    }
    fn background(
        &self,
        theme: &Theme,
        enabled: bool,
        _hovered: bool,
        _pressed: bool,
    ) -> Option<Color> {
        Some(if enabled { theme.track } else { theme.control })
    }
}
```

A switch says the rest of what the table lists, and sends its message:

```rust
// Before: ..Element::new(key, Kind::Switch), and the kernel took the rest from the variant
ui.push(Element {
    text: label.to_owned(),
    enabled: ui.enabled,
    control: Control::Widget(Box::new(Pill(on))),
    ..Element::new(key, Kind::Widget)
});
ui.set_handler(Handler::Message(on_toggle(!on)));

impl WidgetKind for Pill {
    // What the inspector calls the node: before, the name of its `Kind`
    // variant, `"Switch"`.
    fn name(&self) -> &'static str {
        "Pill"
    }
    // A pressed role is enough for a click and the Activate action; Enter and
    // Space also need the Tab stop below.
    fn role(&self) -> Option<Role> {
        Some(Role::Checkbox)
    }
    fn checked(&self) -> Option<bool> {
        Some(self.0)
    }
    // A stop of the Tab order, as `Kind::Switch` was.
    fn focus_stop(&self) -> bool {
        true
    }
    // Its text is measured and placed as a label's, a form field around it
    // gives it the field's label, help and error, and assistive technology
    // reads it as a switch and not as a plain check box.
    fn flags(&self) -> WidgetFlags {
        WidgetFlags::TEXT_LEAF | WidgetFlags::TAKES_VALUE | WidgetFlags::SWITCH
    }
    // The room before the text, where the track is drawn: the track and its gap.
    fn lead(&self) -> f32 {
        SWITCH_TRACK.0 + 10.0
    }
}
```

## 18. `Key::F2` is a constant, not a variant

`Key::F2` was a variant of `Key`, and F2 is a function key like the others, so the winit host sends `Key::F(2)` where it sent the variant `Key::F2`, and a command whose shortcut is `ShortcutKey::Named(Key::F(2))` now fires. `Key::F2` is still there, as an associated constant for `Key::F(2)`: as an expression, in `==` and in a `match` on a `Key` it compiles as before. What an associated constant cannot do is be imported or match through a reference. `use glassmere::Key::F2;` fails with ``unresolved import `glassmere::Key::F2` ``, `F2` after `use glassmere::Key::*;` with ``cannot find value `F2` in this scope``, and `match &key { Key::F2 => .. }` with `mismatched types`, expected `&Key`, found `Key`. Write `Key::F2`, and match `key` or `*key`. Worst is a bare `F2` in a pattern after `use glassmere::Key::*;`: it compiles, but as a binding that matches every key, so the arms after it are never reached and the compiler only warns (`unreachable pattern`, and `non_snake_case` on `F2`). Write `Key::F2` or `Key::F(2)` there; `#![deny(unreachable_patterns, non_snake_case)]` makes the compiler stop on it.

```rust
// 0.1.9: use glassmere::Key::F2;  match &key { F2 => .. }
let action = match *key {
    Key::F2 => "edit",
    _ => "other",
};
```

## What 0.2 left alone

`Style::default()` still has a 12 px `gap` and a `shrink` of 0. The notes of 0.1.9 said that changing them waited for 0.2.0, and they were not changed: every row and column you wrote is laid out with them, and other values would have moved them all without a compile error. There is nothing to do. For a container that should behave as `display: flex` does in a browser, start from `Style::web()`, which has `gap` 0, `shrink` 1 and stretching `align_items`; [Coming from the web](docs/from-the-web.md) lists the other defaults that differ.

## If something is not here

An error this guide does not explain is a hole in the guide. Please [open an issue](https://github.com/glassmere/glassmere/issues/new/choose) with the compiler's message, or a pull request that adds the row.
