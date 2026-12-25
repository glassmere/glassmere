# Markup and the designer

A view can be written in a `.glass` file instead of Rust. The file is read while the application runs, so it changes without a rebuild, and `glassmere-designer` previews and edits it without an application around it. It needs the `markup` feature of `glassmere`.

```text
// counter.glass
data { count: 3, name: "Ada" }            // values to preview with

column { padding: 24; gap: 12
    label.title "Hello, {name}"
    label "Clicks: {count}"
    row { gap: 8
        button "Decrease" { on-click: decrease; enabled: count > 0 }
        button "Increase" { on-click: increase; background: #16695f }
    }
    input "Name" { bind: name; placeholder: "Who are you?" }
    if count >= 10 { label "That is a lot." } else { label "Keep going." }
    for item, index in items { label "{index + 1}. {item.title}" }
}
```

## The language

An element is its kind, an optional `.class` from the stylesheet, optional text, and optional braces holding `name: value` properties and child elements. Properties end at the end of the line or at `;`. A property the element does not know is a style property in the [stylesheet's](styling.md) syntax (`padding: 12`, `hover.background: #22b0a0`); a style value may hold `{expressions}`. An unknown name is an error when the file is read, with or without `{}`; a value that the style refuses, which is only known when the view is shown, is reported in `Context::style_warnings`.

| Element | Text | Properties | Events |
|---|---|---|---|
| `column` `row` `box` `grid` `scroll` | | | |
| `spacer` | | | |
| `label` | shown | `selectable` | |
| `button` `link` | shown | | `on-click` |
| `checkbox` `switch` | label | `checked`, `bind` | `on-toggle` |
| `radio` | label | `selected`, `option`, `bind` | `on-select` |
| `slider` | name | `value`, `min`, `max`, `step`, `bind` | `on-change` |
| `input` | name | `value`, `placeholder`, `password`, `bind` | `on-change`, `on-submit` |
| `number` | name | `value`, `min`, `max`, `step`, `decimals`, `suffix`, `bind` | `on-change` |
| `progress` | name | `value` (0 to 1; none for indeterminate) | |
| `spinner` | name | | |
| `combo` | name | `items`, `selected`, `bind` | `on-choose` |
| `image` | description | `src`, `fit` (`contain`, `cover`, `fill`, `none`) | |
| `tabs` holding `tab "Title" { }` | | `selected`, `bind` | `on-select` |
| `collapsible` | heading | `open`, `bind` | `on-toggle` |

Every element except a `tab` also takes `enabled`, `tooltip` and `key`. A `tab` shows only its text and what is inside it. A use of a component takes `key` and the parameters of its component; `enabled` and `tooltip` have no meaning of their own there. A property written twice takes the last. What has no effect (a class or child elements on a use of a component, its first parameter given as text too, `key`, `enabled` or `tooltip` on a `tab`) is reported in `Context::style_warnings`.

A class or style property is the widget's style for `checkbox`, `radio` and `spinner`, in place of its default one. Style properties written on a `checkbox` or a `radio` are laid over a button's style, so `background` alone keeps its padding; a `spinner` takes the style in place of 24 by 24, and a width or height the style leaves out stays 24. A `slider`, `tabs` and `tab` have no style of their own, so when the element has a class, a style property or the designer's ring, it is declared inside a box that carries the style: around the slider, around the tab strip and page of `tabs`, and around the content of a `tab` (which is declared only while that tab is shown). Without any of them no box is added.

`key: value` names the element by the value, scoped to the parent it is declared in. Without `key` an element in a loop is named by its position in the loop, so when the loop reorders, focus, scroll position and a field's caret stay with the position. With `key: item.id` they stay with the item. Two elements in one parent may not have the same key, in a loop or not; a debug build panics with `duplicate widget key`. In nested loops the key has to differ between all the items of the inner loop over all the items of the outer one, such as `key: "{a.id}-{b.id}"`. Two loops in one parent do not share keys.

Values are expressions over the application's `Values`: names and `a.b` paths, numbers, `"text with {names}"`, `true`, `false`, `none`, `[lists]`, `{records: 1}`, the operators `! - * / % + - == != < <= > >= && ||`, `condition ? this : that` and `len(list)`.

- `if condition { } else if other { } else { }` and `for item, index in list { }` choose and repeat elements.
- `component Card(title, body) { ... }` at the top level defines an element, used as `Card { title: "Hello"; body: text }` or, for the first parameter, `Card "Hello"`.
- `data { ... }` holds the values the designer previews with. `Markup::defaults` returns them, so an application can start from the same ones.

A mistake is reported with its line and column, and names what was expected: ``line 2, column 5: unknown element `buton`; there are column, row, box, grid, scroll, spacer, label, button, link, checkbox, switch, radio, slider, input, number, progress, spinner, combo, image, tabs, tab, collapsible``.

## In an application

```rust
use glassmere::markup::{LiveMarkup, MarkupEvent, Value, Values};

struct Counter { view: LiveMarkup, values: Values }

impl App for Counter {
    type Message = MarkupEvent;

    fn update(&mut self, event: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {
        // Widgets with `bind` store their own value.
        if self.values.apply(&event) {
            return;
        }
        let count = self.values.get("count").and_then(Value::number).unwrap_or(0.0);
        match event.name.as_str() {
            "increase" => { self.values.set("count", count + 1.0); }
            "decrease" => { self.values.set("count", count - 1.0); }
            _ => {}
        }
    }

    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.view.show(ui, &self.values, |event| event);
    }
}
```

`on-click: name` sends a `MarkupEvent` called `name`, and `on-click: remove(item.id)` one with an argument. `bind: path` shows the value at `path` and sends an event that `Values::apply` stores back there. In a loop or a component, `bind: item.done` stores at the place in `Values` the item or parameter was read from, such as `todos.2.done`; a value that is worked out, such as an index or an item of a list written in the file, has no such place, which `Context::style_warnings` reports.

`LiveMarkup::new(path)` reads the file again whenever it changes (the host looks at it as it does at a stylesheet, see [styling](styling.md#stylesheets)) and keeps showing the last version that parsed, with the error above it. `Markup::parse(include_str!("counter.glass"))` is the same view with the file's text built into the binary, for a release. A markup view is one part of `App::view` like any other: it can sit beside widgets declared in Rust, and several files can be shown in one window, directly under one parent or each in a container of its own (`ui.column(..)`). The keys of a view's top-level elements begin with the file, line and column of the `show` call that declared it, so views declared by calls at different places do not share keys. Views declared by one call, such as `show` in a loop or in a helper that is called twice under the same parent, do, and a debug build panics with `duplicate widget key`; give each its own container, or call `show` from different places.

Widgets keep their identity across edits of the file as long as the elements before them stay; state such as focus, scroll position and a field's caret survives a reload.

## The designer

```sh
cargo install glassmere-designer
glassmere-designer view.glass [--style sheet.style]
```

The window shows the view with the values of its `data` block, and follows every change saved to the file from any editor. Without `--style`, a stylesheet with the file's name beside it (`view.style`) is used, and it reloads as well.

- **Outline** on the left lists the top-level elements, with their conditions and loops; the elements inside a component's body are not in it, and are selected with **Pick element**. Selecting one there, or with **Pick element** and a click in the preview, outlines it in the preview.
- **Element** on the right edits the selected element's text, class and properties, adds and removes properties, moves the element among its siblings, deletes it, and adds a new element inside or after it. Every change is written to the file at once, through a temporary file renamed over it, so that no other program reads it half written; one that would not parse stays in its field with the error under it and the file is left alone. When the file cannot be written, the error stays under the element until a write succeeds or the file is read again, and the change stays in the window and is written with the next one. If another program changes the file and the selected element is not the same at its place any more, the selection is cleared.
- **Data** edits the values the view reads, to try it in other states, and **Events** lists what its widgets send.
- **Preview size** shows the view at a fixed size, such as a small display's.

The preview is the real widgets: buttons click, fields take text, and `bind` works.

### In VS Code

[`editors/vscode`](../editors/vscode) is an extension with syntax highlighting for `.glass` files and a **Glassmere: Show Preview** command that opens the designer on the file being edited. The preview follows saves; with `"files.autoSave": "afterDelay"` it follows typing.

## Limits

- The interpreter covers the elements in the table. Lists, trees, data grids, docking, editors and custom widgets are declared in Rust, beside the markup view.
- Expressions read values and do not change them: logic lives in `App::update`.
- The designer edits one file. A component is edited where it is defined, not through its uses.
- Nesting is limited to 64 levels. Elements, `if` and `for`, `else if` branches, parentheses, brackets, signs, a run of operators and a text inside the `{}` of another text each count as one; deeper is an error that names the limit.
- A stack overflow aborts the process, so the limit is meant to keep reading, showing and dropping a file within 1 MiB, the main thread of a Windows program. Measured in an unoptimised build, which needs the most: a file nested to the limit takes up to 0.6 MiB to read, and 0.5 MiB to show as `column` elements or 0.85 MiB as `collapsible`, the heaviest. A test shows every kind of nesting to the limit on a 1 MiB stack.
- A show takes about 7 KB of stack per level of `column` and 13 KB of `collapsible` in an unoptimised build, so 64 levels fit in 1 MiB. A component's body is read apart from its uses, so a show counts the levels through the components too, and leaves out what is deeper than 64, which `Context::style_warnings` reports.
- A show stops after 100,000 elements, conditions and loops, and leaves out a component that is used more than 32 levels deep. Each is reported in `Context::style_warnings`. A component that uses itself needs a condition to end it.
