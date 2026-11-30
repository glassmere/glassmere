# Migrating from 0.1 to 0.2

0.2 is the release that makes the API ready to stay put. Before 1.0 a breaking change raises the minor version, so everything that had to change did so here, and the changes are mostly mechanical: most of them make a later release able to add things without breaking you. A typical application needs a handful of edits and no redesign.

This guide lists every breaking change, in the order the compiler is likely to show them to you, with the edit that fixes each. It was built from the changelog and from a diff of the public API snapshot (`crates/glassmere/tests/snapshots/public-api.snap`) between 0.1.9 and 0.2, so a change that is not here is not in the API. Every "after" snippet is compiled by the workspace (`book/snippets/tests/migration.rs`). What 0.2 adds is in the [changelog](CHANGELOG.md).

## Start here

```toml
[dependencies]
glassmere = "0.2"
```

- **Rust 1.92 or newer.** 0.1.9 needed 1.90. The native menu, file dialog and tray crates raised it.
- **wgpu 30.** It is part of the public API through `AppOptions::gpu`, `CustomDraw` and the renderer. An application that draws with wgpu itself needs wgpu 30 too, and with it whatever changed in wgpu between your version and that one. Most applications use `glassmere::render::wgpu` and need nothing else.

Then `cargo check` and work through the table. Most of the errors you meet are one of the first four rows.

| The compiler says | Section |
| --- | --- |
| `non-exhaustive patterns: ... not covered` on a `match` | [1](#1-match-on-an-enum-needs-a-_-arm) |
| `missing field ... in initializer of ...` | [2](#2-struct-literals-end-with-default) |
| `cannot create non-exhaustive struct using struct expression` | [3](#3-structs-the-framework-fills-in-cannot-be-built) |
| `expected Option<Box<...>>, found Option<...>` on a `Style` field | [4](#4-style-keeps-its-rare-fields-in-a-box) |
| `no variant ... LineCap` / `no method named dashed`, `with_cap` | [5](#5-strokes-say-how-they-are-drawn) |
| `no method named rope` / `state_mut`, or `no field changed` on `RichEditorResponse` | [6](#6-removed) |
| Nothing: a test or a screenshot differs | [7](#7-behaviour-that-changed-without-an-error) |

## 1. `match` on an enum needs a `_` arm

Most public enums are now `#[non_exhaustive]`, so that a later release can add a variant without breaking your `match`.

```rust
fn describe(role: Role) -> &'static str {
    match role {
        Role::Button => "a button",
        // New variants arrive in minor releases, so a match on a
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

A few closed sets stay exhaustive, because a new variant would not make sense; [API stability](docs/api-stability.md#what-a-release-can-add) lists them.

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
| `AppOptions` | `min_size`, `max_size`, `pressable_cursor` |
| `Semantics` | `switch`, `checked`, `selected`, `expanded` |
| `TextStyle` | `align`, `line_height`, `letter_spacing` |
| `Style` | many, for margins, borders, wrapping, `z_index`, `hidden`, `cursor` and the like; see the changelog |
| `Stroke` | `join`, `miter_limit`, `cap`, `dash` (see [5](#5-strokes-say-how-they-are-drawn)) |

`Stroke` and `DialogOptions` now implement `Default`, so they can end this way too. `examples/dial-widget` shows a widget crate that does.

## 3. Structs the framework fills in cannot be built

Structs the framework fills in and the application only reads are now `#[non_exhaustive]`. Reading their fields is unchanged. What stops working is building one yourself, and naming every field in a pattern without `..`:

```rust
let FrameStats { frame, .. } = stats;   // the `..` is now required
```

You will meet this in a custom host, a test that fakes what a host reports, or a tool that reads the inspector's records. The structs are:

- **`glassmere`:** `CollectionInfo`, `DockLayoutError`, `DragInfo`, `FrameDiagnostic`, `FrameStats`, `GestureResponse`, `GraphNode`, `MemoryReport`, `NodeDetails`, `NodeSnapshot`, `Pen`, `ResolvedText`, `RichEditorResponse`, `StyleSheetError`, `Swipe`, `WidgetInput`.
- **Renderers:** `CustomDraw`, `DriverMemory`, `GpuPassTime`, `GpuProfile`, `MemoryStats` and `RenderStats` in `glassmere-render-wgpu`; `CpuStats` in `glassmere-render-cpu`.
- **Tooling:** `EventRecord`, `FrameRecord`, `InspectedNode`, `InspectorResponse` and `LayerRow` in `glassmere-devtools`; `FluentError` in `glassmere-fluent`.

To test code that takes one of these, run the real thing through `glassmere-testing`'s `Harness`, which produces them, rather than constructing them.

## 4. `Style` keeps its rare fields in a box

`Style::transition`, `layout_transition`, `enter`, `exit`, `animation` and `background_image` are `Option<Box<_>>`, so a node that sets none of them carries a pointer for each. `Style` went from 912 bytes to 552, and building, moving and comparing one for every node of a frame is faster.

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

Path styling moved from the `Path` to the `Stroke`, so that every renderer draws it the same way and a path can be filled with a gradient, dashed with an offset and stroked with a miter limit. `Stroke` gained `join`, `miter_limit`, `cap` and `dash`, and is no longer `Copy`, because its dash pattern is a `Vec`. `Primitive::Path`'s `fill` is an `Option<Fill>` (a brush and a fill rule), which a colour converts into.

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
| `Path::dashed(&[6.0, 4.0], 0.0)` | `Stroke { dash: Some(Dash::new([6.0, 4.0])), .. }`, with `Dash::offset` for the phase |
| `LineCap`, `LineJoin` | `Cap`, `Join` |
| `fill: Some(color)` | `fill: Some(color.into())` |
| a `Stroke` copied by value | `.clone()` |

`examples/paths.rs` shows joins, caps, dashes, both fill rules and gradient fills. The embedded renderer draws caps and joins, but not dashes.

## 6. Removed

0.1.9 deprecated both of these, with a note that they would go in 0.2. The path methods that went are in the section above.

```rust
// `TextDocument::rope` exposed the ropey type. The document answers for its own text:
let all: String = document.text();
let first: String = document.line(0);
let length: usize = document.len_chars();

// `Harness::state_mut` is `Harness::app_mut`.
let app = harness.app_mut();
```

`RichEditorResponse::changed` and `selection_changed` are gone too. `Ui::rich_editor` never set them, so they were always false. You apply each `RichOp` in `update`, so read the document there. `link_at_cursor` is unchanged.

## 7. Behaviour that changed without an error

These compile unchanged. Look at them when a test, a snapshot or a screenshot differs.

- **A lone `/` in a dock layout's text is an error.** `DockLayout::parse` used to treat it as a comment and drop the rest of the line. Only `//` starts a comment, and a stray `/` now fails with the line it is on.

- **The focus ring follows how focus was given.** A widget that takes no typed text shows its ring after the keyboard (Tab, the arrow keys) and not after a click or a touch, as in a browser. A text field always shows it, and so does a window before the first press. A test that looks for a ring in the scene after `click` sees none: focus the widget with Tab, or with `Action::Focus`, first.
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

- **A gradient whose start and end are the same point** paints its last stop on the GPU, as it already did on the CPU. The GPU used to paint the first.
- **The focus ring of a rounded node** is a stroked rounded outline inside its box, drawn over its fill. A node with a gradient or a translucent background no longer loses it while focused.

## 8. Custom GPU drawing

If you register drawing with `AppOptions::gpu` and `Renderer::set_custom_draw`, two things changed. `CustomDraw` is `#[non_exhaustive]` (you only read it, so nothing to do), and it has a new `format` field with the format of the target, which a pipeline's colour target has to match. Stop guessing it. The new `Ui::gpu_view` declares the hole for you, with its size, its events and a fallback for the CPU renderer; see [renderers](docs/renderers.md#an-applications-own-drawing).

## If something is not here

An error this guide does not explain is a hole in the guide. Please [open an issue](https://github.com/glassmere/glassmere/issues/new/choose) with the compiler's message, or a pull request that adds the row.
