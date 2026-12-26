# Where state lives

Ordinary Rust state is the model. The application owns its data in a plain struct, `update` changes it in answer to a message, and `view` declares what it looks like. The framework keeps only what it must to make a window behave: focus, scroll offsets, editing history, animation clocks, caches.

```rust
#[derive(Clone)]
enum Msg { Add }

struct Counter { count: u32 }

impl App for Counter {
    type Message = Msg;
    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message { Msg::Add => self.count += 1 }
    }
    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.button(Button::new("Add one").on_click(Msg::Add));
        ui.label(format!("{}", self.count));
    }
}

run(options, Counter { count: 0 })
```

There is no store to register with and no context provider. `view` reads `&self`, so only `update` changes the state; a widget says what it sends, and the framework delivers it. Small programs that would rather not name messages can use `run_with`, whose message is an `Action<S>`: a closure applied to the state.

## Which one to use

Start with plain fields and a message for each change, and move to another only when the left-hand column describes your case. Run an example with `cargo run -p glassmere-examples --example <name>`.

| Idiom | Use it when | Example |
| --- | --- | --- |
| Plain fields, a named message for each change | The default: something the user did changes a field. | `counter` |
| [`bind` and `change`](#fields-without-messages) | Many fields only need writing, and nothing beyond the field follows. | `bindings` |
| `Component` | A part of the screen has state and messages of its own, or appears more than once. | `workbench` |
| [State types](#what-the-framework-keeps): `ListState`, `GridState`, `TextDocument`, `FindState` | A widget keeps a selection, a scroll position or an edit history that the application holds or reads. | `application`, `editor` |
| [`Effects::spawn`](#work-on-other-threads) | Work that takes long and can be cancelled or superseded by a newer request. | `tasks` |
| [`Store`](#when-ordinary-state-is-not-enough) | A value is derived from several others, is expensive, and is read in several places. | `reactive` |
| [`Ui::memo`](#declaring-less) | A large subtree that most messages leave as it is. | `memo` |
| [`App::view_state` and `bound_label`](#declaring-nothing) | A screen is mostly a few values that change. | `bound` |
| [`DockLayout`](#docking-layouts) | A workspace of panels that the user rearranges. | `docking` |

## Fields without messages

A form with twenty fields does not need twenty message variants and twenty arms in `update`. Give the message one place for a change, and bind each field to the state:

```rust
use glassmere::app::{Action, bind, change};

#[derive(Clone)]
enum Msg {
    Set(Action<Form>),
    Submit,
}

impl From<Action<Form>> for Msg {
    fn from(change: Action<Form>) -> Self {
        Self::Set(change)
    }
}

fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
    match message {
        Msg::Set(change) => change(self),
        Msg::Submit => self.send(),
    }
}

fn view(&self, ui: &mut Ui<'_, Msg>) {
    ui.text_input("Name", &self.name, bind(|form: &mut Self, name| form.name = name));
    ui.checkbox("Subscribe", self.subscribed, bind(|form: &mut Self, on| form.subscribed = on));
    ui.button(Button::new("Clear").on_click(change(|form: &mut Self| form.name.clear())));
    ui.button(Button::new("Submit").on_click(Msg::Submit));
}
```

`bind` takes what the widget reports and writes it; `change` is a message that changes the state and needs no name. `view` still only reads, and every change still goes through `update`, where the one arm applies it. A `Component` binds its own fields the same way, through its own message. Keep a named message for what has consequences beyond the field: a request, a job, another window, anything `update` needs `Effects` for, or anything a test or a log should be able to name.

A bound field whose setter captures nothing, like the ones above, costs a declaration no more allocations than a text field that sends a named message from a function (`Msg::Name`); the change is allocated when the widget reports. A setter that captures something, such as the index of a row, is stored with the widget's handler, which is one allocation per declaration, and it must be `Clone`. A check box builds the change for its next state while it is declared, so a bound check box costs one allocation per declaration more than one that sends a named message. `change` is made at declaration too, one allocation each time. These costs are per widget and per declaration, so a list of thousands of rows pays them thousands of times. `examples/bindings.rs` is a form written this way.

## What the framework keeps

Each node keeps what an application should not have to: whether it has focus, how far it is scrolled, what is selected in it, the undo history of a text field, where an animation is. That state belongs to the node's identity, which is the source line that declares the widget within its parent, plus how many widgets that same line declared before it, so it survives every declaration of the same shape. A widget behind an `if` does not move the identity of the ones after it.

A line that runs in a loop declares its widgets by their order. Insert, remove or reorder the items and that order stops meaning the same thing from one frame to the next, so the state lands on the wrong row. `ui.keyed(item.id.to_string(), |ui| ..)` names a widget from the data instead:

```rust
for row in &self.rows {
    let id = row.id;
    ui.keyed(row.id.to_string(), |ui| {
        ui.text_input("Name", &row.name, move |name| Msg::Rename(id, name))
    });
}
```

A key that changes every frame throws all of it away. After eight declarations in a row in which a parent created as many children as it removed, in their places, the framework says so as an `UnstableIds` diagnostic, and in debug builds the host prints it once on stderr as well, unless a `tracing` subscriber collects it.

State an application does want to hold and pass in has an explicit type: `ListState`, `GridState`, `PropertyGridState`, `FindState`, `TextDocument`, `RichDocument`, `DockLayout`. All but `ListState` have an `apply` for the messages their widget sends; for a list or a tree, `update` reads the `GridMsg` and calls `ListState::select` or `ListState::reveal` itself.

## Getting answers back

Input taken between frames is turned into messages through the handlers the last declaration left on each node, and the whole batch is delivered to `update` before the view runs again. The view therefore reads state that is already up to date, and runs at most once per batch.

What `update` wants done that is not a change to its own state goes through `Effects`: the clipboard (`copy`, `paste`), focus requests, a file dialog (`choose_files`), toasts, the theme, notifications, windows. Anything that answers later, such as a paste or a chosen file, answers with a message of the application's choosing.

`request_focus(key)` moves the keyboard focus to what the view declared under `Ui::keyed(key, ..)`, once the view has run. The key does not have to be on the control itself: on a code editor, rich editor or text area it focuses the text, and on a column, a form or a panel it focuses the first widget inside that Tab would reach, past hidden and disabled ones. A focusable widget with the key wins over a container with it, and a key that names nothing focusable leaves the focus where it is. `examples/ide.rs` keys each code editor so that a click on a problem or an outline entry puts the caret, and the keyboard, there.

## Work on other threads

```rust
fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
    match message {
        Msg::Search(query) => {
            effects.spawn("search", move |out| {
                for record in find(&query) {
                    if out.cancelled() { return; }
                    let _ = out.send_blocking(record);
                }
            }, Msg::Found);
        }
        Msg::Found(record) => self.results.push(record),
    }
}
```

A job can be cancelled (`Effects::cancel(key)`, or the `Cancel` that `spawn` returns), a newer job supersedes the one before it under the same key, and a superseded job's results are dropped before `update` sees them, which is what makes search-as-you-type correct. A job still running when the application's driver is dropped is cancelled too. No executor is started: `spawn` runs the job on a thread of its own, named `glassmere-task:` and the key, and a future runs inside one (see below). `Effects::channel` is the plainer version when messages from elsewhere are all that is needed; it can be opened in `App::init`, which runs once before the first view.

A key belongs to the `Effects` it is used on. A `Component` gets its own from `Effects::map`, so two components, or a component and the application that holds it, can each have a job under "load" without superseding, cancelling or seeing each other's. A component is told apart by the function or closure given to `map`, so the rows of a list that share one closure share their keys, and the row goes in the key.

A job that panics ends like one that returned, with the panic logged as an error on the `glassmere::diagnostics` target. A job the application has to hear a failure from catches it and sends it.

### Futures

A job is a closure on a thread, and a future runs inside one. That needs nothing from the framework, and works with whatever runtime the application already has:

```rust
// A future on a tokio runtime the application owns (kept in the app, and cloned as a handle).
Msg::Fetch => {
    let handle = self.runtime.handle().clone();
    effects.spawn("fetch", move |out| {
        let answer = handle.block_on(async { fetch().await });
        let _ = out.send_blocking(answer);
    }, Msg::Fetched);
}

// A future that needs no runtime of its own: run it to the end on the job's thread.
Msg::Wait => {
    effects.spawn("wait", |out| {
        let _ = out.send_blocking(pollster::block_on(async { compute().await }));
    }, Msg::Waited);
}
```

Both forms were compiled against this release. Cancelling and superseding behave as for any job, with one caveat: the framework stops delivering what a cancelled job sends, but it cannot stop a future that is already awaiting, so a job that should end early looks at `out.cancelled()` between awaits or races the future against it. Why there is no `spawn_future`, and what one would cost, is in [the design note](design/async-effects.md). The threads the framework starts, and what a panic in a job or in `update` does, are in [architecture](architecture.md#threads-panics-and-failures).

## When ordinary state is not enough

`Store` is optional and small: signals hold values, memos derive them and record what they read, a change marks what depends on it, and a memo recomputes when it is next read. A memo follows only the values of its own store: what it reads from another one is not recorded, and it stays as it was when that changes. A signal or memo leaves its store when the last handle on it is dropped.

```rust
let store = Store::new();
let quantity = store.signal("quantity", 3.0);
let price = store.signal("price", 12.5);
let (count, each) = (quantity.clone(), price.clone());
let subtotal = store.memo("subtotal", move || count.get() * each.get());
```

It earns its place when a value is derived from several others, expensive to produce and read in several places. Written by hand that is a cache and a set of invalidation rules, and the rules are what rot. `Ui::observe(&store)` shows the graph in the inspector's State tab: what each derived value read, and which one moved last.

It is single threaded, like everything else a view touches. Work on another thread reaches a signal through a message.

## Declaring less

`Ui::memo` skips a subtree whose state has not changed:

```rust
ui.memo(&(&self.rows, self.selected), style, |ui| { .. });
```

The retained subtree stays exactly as it was, so it still paints and scrolls, and the handlers it left keep sending. The state must cover everything the content reads, `ui.window_size()` among it: a memo is not run for a resize. `Store::version` and `Signal::version` are hashable, so a store plugs straight in. Content that declares something outside its subtree is not skipped: a dialog, a title bar, a menu bar, a file (as an image, a background or a text), or `ui.observe`. Nor is content whose declaration follows scrolling or layout: a virtual list, tree or grid, a property grid, a text area or code editor, or `Ui::responsive`; nor content that calls `ui.request_redraw`, nor a memo inside a form field. Keep those out of a memo that should be. A memo also runs while a menu or list inside it is open, when the hover, focus or press of something it read moves, when input moved a control in it, such as a slider, when a split, a custom widget or a dock with floating groups in it gets another size (for a split, when the window does), and after the theme, the style sheet, the language, a key binding, whether it is enabled, or what the host says about the window changed.

`examples/memo.rs` keys a 500-row list on the two values it reads, so a click on a counter beside it declares the counter and skips the list; a switch turns the memo off for comparison. `FrameStats::skipped` counts the memos a frame skipped, and the inspector's Frames tab shows the declare time it saves.

## Declaring nothing

`Ui::memo` skips the content of a subtree, but the view still runs down to it and declares everything outside it. For a screen that is mostly a few values that change, the whole view can be skipped, and the values that change are followed in the tree.

```rust
fn view(&self, ui: &mut Ui<'_, Msg>) {
    ui.bound_label(&self.caption);              // a Memo<String> or a Signal<String>
    ui.button(Button::new("Add").on_click(Msg::Add));
}

fn view_state(&self) -> Option<u64> {
    Some(0)                                      // the view reads nothing else
}
```

`App::view_state` is a promise: the view reads nothing from `self` but what the returned value hashes and the sources of its `bound_label`s. A message after which it is equal to what it was when the view last ran does not run the view. The label is then brought up to date in the retained tree: its text is replaced, measured again if that changes its size, and repainted, and the accessibility tree gets the new text. A message after which it differs runs the view as before, and so does everything else that always did: a resized window, a hover, focus or press the view asked about through a `Response` or a `Region`, the input modality it asked for with `Ui::focus_from_keyboard`, a theme, locale or `Ui::request_redraw`, input that no handler answered, and input that moved a control, such as a slider: a value that `update` refused goes back. The default, `None`, runs the view after every message.

So the view of the `bound` example still runs on a resize and when Tab moves keyboard focus: Tab is input no handler answered, and fields, grids and custom widgets read focus while they declare, without a `Response`. That is by design: it runs once per such change, not per frame, and a message or timer that changes only bound values still does not run it.

Return a hash of whatever the view reads that is not bound, or a counter that `update` bumps when it changes: the number of rows the view lists, say. A view that reads state it did not hash shows stale content after a message, which is the same mistake as the state of a `Ui::memo` that does not cover its content.

A label is bound by key like any widget: keep its place in the view stable. A label that is declared without a source on a later run is an ordinary label again. Only the text of a plain label is bound in this release.

## Docking layouts

`DockLayout` is the layout of a docked workspace: a tree of splits and tab groups, floating groups and detached windows. It is plain data the application owns. `Ui::dock(&layout, &panels, options, Msg::Dock, |ui, id| ..)` draws it and sends a `DockAction` for every move, resize, selection, close and raise; `update` applies it with `layout.apply(action)`, which returns whether the layout changed (a raise of the frontmost float, or a float rectangle it already has, changes nothing). `Ui::dock_window` draws one detached window from `view_window`. A panel is a `DockPanel::new(id, title)`, or `pinned` when it cannot be closed. `DockLayout::show`, `move_panel(id, DockTarget)`, `redock` and `remove_window` change it from code.

A tab dragged onto a drop indicator docks on the side of the screen the indicator and its preview are on, in left-to-right and right-to-left windows alike; the `DockZone` that the action carries is a side of the layout (`Left` is the first side of a split, which is on the right in a right-to-left window), and `move_panel` takes it the same way. A tab dropped on a tab strip sends a `DockTarget::Tab` whose `index` counts the group's full list of panels, so panels the application does not declare do not shift it. The indicators and the preview are drawn above floating groups, and an indicator under the pointer is the drop even where a float lies beneath it.

```rust
let layout = DockLayout::new(DockNode::row(
    0.22,
    DockNode::tabs(["files", "search"]),
    DockNode::column(0.7, DockNode::tabs(["editor"]), DockNode::tabs(["output"])),
));
```

`to_text` and `DockLayout::parse` save and restore it, and the `serde` feature derives `Serialize` and `Deserialize` as well. A divider or a float dragged by the pointer sends an action on every move; to save once per drag, put the dock in a capturing pointer `event_area` and save on its `UiEvent::PointerUp`, as the docking example does. The text form:

```text
dock v1
main {
    split horizontal 0.22 {
        tabs 0 "files" "search"
        split vertical 0.7 {
            tabs 0 "editor"
            tabs 0 "output"
        }
    }
}
float 300 140 320 220 {
    tabs 0 "preview"
}
window 1 640 480 {
    tabs 0 "inspector"
}
```

`tabs` takes the active index and the panel ids; `split` an axis and the fraction given to the first child. `float x y width height` holds one `tabs` group and `window id width height` a split or tabs node of its own. Parsing drops duplicate panel ids. `//` starts a comment. Splits may nest 64 levels deep. A malformed file, or one nested deeper, is a `DockLayoutError` naming the line. `retain_panels(keep)` drops the ids that `keep` rejects, such as ones the application no longer has. Opening a detached window is the application's job: see `examples/docking.rs`, which opens an OS window for each `layout.windows` entry and calls `redock` when one closes.

## State that outlives the process

`App::save_state` hands the development runner a string to keep across a rebuild, and `glassmere::hot::saved_state` reads it back on the next start. It is for the edit-and-see loop, not for saving documents: an application saves its own files.
