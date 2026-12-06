# Layout and style

So far the window is a column of widgets with no shape. Layout is flexbox and grid, through Taffy, and a `Style` says how a node takes part.

```rust,ignore
{{#include ../snippets/examples/tasks_layout.rs:view}}
```

## Containers

- `ui.column(style, |ui| ..)` stacks children, `ui.row(..)` puts them side by side.
- `ui.scroll(..)` is a vertical viewport. Give it a constrained height, as here with `flex(1.0)`, and it scrolls when its content is longer.
- `ui.grid(..)` places children in tracks, with named areas and spans, and `ui.container(..)` is a column with a background and a clip.
- `ui.spacer(style)` only takes room: with `grow(1.0)` it pushes what follows in a row to the far end.

A container takes a closure: the widgets declared inside it are its children, and the closure is how nesting is written. There is no builder to hold on to.

## Style

`Style` is a builder, and it applies to one node:

```rust,ignore
let card = Style::default()
    .width(Length::Percent(1.0))
    .padding(12.0)
    .gap(8.0)
    .radius(8.0);
```

- Sizes are `Length::Auto`, `Px(f32)` or `Percent(f32)`, with min and max bounds and aspect ratio.
- `flex(1.0)` grows to fill the room the siblings leave. Children do not shrink unless asked.
- Text properties (`foreground`, `font_size`, `font_family`, `font_weight`) are *inherited*: set them on a column and everything inside follows, unless it sets its own.
- Hover, pressed, focused and disabled are overrides: `on_hover(Paint { background, .. })`. They repaint; they never change layout.

[Styling](https://github.com/glassmere/glassmere/blob/main/docs/styling.md) lists all of it, including margins, borders, wrapping rows and the focus ring.

## Why it is cheap

Changing a colour or a hover state asks for a repaint. Changing a width or a gap asks for layout. Changing neither asks for neither, and the framework knows which because it compares your declaration with the last one. [The architecture page](https://github.com/glassmere/glassmere/blob/main/docs/architecture.md#invalidation) has the full table of what a change costs.

You can watch this happen: open the inspector with <kbd>F12</kbd> and look at the Frames tab while you click a checkbox. The declare, layout and paint phases are timed separately.

Next: [components and functions](components.md).
