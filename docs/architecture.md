# Kernel architecture

```text
   App::update  <--  messages  <--  handlers
        |                              ^
   App::view -> Ui declarations        |
                |                      |
        reconciliation -----------------+
                |
       retained node tree
       /        |        \
    input    Taffy       AccessKit
   + focus   layout    (OS accessibility)
                |
         ordered Scene
                |
   renderer: wgpu + glyphon, CPU, or embedded
                |
   host: winit window, test harness, or firmware loop
```

The retained node is the shared identity for hierarchy, layout, hit testing, focus and semantics. Taffy's internal layout IDs are implementation details; public `NodeId`s are monotonically allocated within a `Context`. The application owns domain state in its `App`. The kernel retains interaction state, cached geometry and the message handlers the last declaration left on each node.

## Where the code lives

The crates form layers; each depends only on the ones below it. `glassmere` is the facade an application depends on, and re-exports the rest behind features.

```text
 glassmere (facade)                 glassmere-designer, glassmere-dev (tools)
     |
 hosts:      glassmere-winit (+ glassmere-win32 on Windows), glassmere-embedded, glassmere-testing
     |
 renderers:  glassmere-render-wgpu, glassmere-render-cpu     extras: glassmere-devtools, -markup,
     |                                                               -derive, -fluent, -icu, -syntax, -image
 text:       glassmere-text (shaping, on cosmic-text)
     |
 widgets:    glassmere-widgets (the built-in widgets, as the UiWidgets trait on Ui)
     |
 kernel:     glassmere-core (tree, layout, input, accessibility, styling, the engines of lists and editors)
     |
 scene:      glassmere-scene (geometry and paint primitives; no_std)
```

`glassmere-bench` and `glassmere-allocations` are benchmarks and an allocation test; neither is published.

Inside `glassmere-core`, code is grouped by layer:

| Folder | Holds |
| --- | --- |
| `src/*.rs` | Models and value types an application uses directly: `dock.rs`, `collection.rs`, `rich_document.rs`, `style.rs`, `theme.rs`. The calendar's model is in `glassmere-widgets`. |
| `src/ui.rs`, `src/ui/` | `Ui`, the builder a view calls: one method per widget, which declares nodes. |
| `src/controls.rs` | `Control`, the closed enum of built-in widget kinds a node can be, and `ControlUpdate`, what input sends back. |
| `src/tree.rs`, `src/tree/` | `Context` and the retained tree, with what is not the tree itself in a few parts declared beside it (`PaintState`, `Overlays`, `HostLink`, `Config` and others, one for each thing it serves): reconciliation (`run.rs`), events (`events.rs`), input per widget family (`*_input.rs`), paint (`paint.rs`, `control_paint.rs`), bounds, clips and popup placement (`bounds.rs`), state-dependent colours, radius and opacity (`appearance.rs`), accessibility snapshots (`snapshot.rs`). |

## Anatomy of a built-in widget

A built-in widget is spread over those layers, so a change to one usually touches several files. Start from its `Ui` method and follow the `Control` variant it declares:

1. **Builder**, in `src/ui/`: the `Ui` method, which declares a node with a `Control` variant and the handler that turns input into the application's message.
2. **Kind and state**, in `src/ui.rs` and `src/controls.rs`: the `Kind` of the node and its `Control`, which holds the state the node keeps between frames. A built-in widget is a `Control::Widget` on a `Kind::Widget` node and states through `WidgetKind` what the kernel would otherwise read from a `Kind`; a new variant of `Kind` is for a layout role or an engine, as the list after the table says.
3. **Input**, in `src/tree/`: `control_input.rs` for simple controls, or the widget family's own `*_input.rs`. Input is queued as a `ControlUpdate` on the node.
4. **Paint**, in `src/tree/control_paint.rs`, or the widget's own file for large ones. Composite widgets such as the dock and the data grid paint nothing themselves: the builder declares ordinary styled nodes.
5. **Accessibility**, in `src/tree/snapshot.rs`: the role, name, value and actions the node reports.
6. **Model**, in `src/` (only stateful widgets): the type the application owns, such as `DockLayout` or `GridState`.

| Widget | Builder | Input | Paint | Model |
| --- | --- | --- | --- | --- |
| Text input, combo box | `ui/controls.rs`, `ui/fields.rs` | `tree/field_input.rs` (text input), `tree/popup_input.rs` (combo box) | `tree/control_paint.rs` | `editor.rs` |
| Calendar, range calendar | `glassmere-widgets/src/calendar.rs` | `glassmere-widgets/src/calendar/kinds.rs` | `calendar/kinds.rs` (today and the cursor) | `calendar/model.rs` |
| Date picker, typed date and time fields | `glassmere-widgets/src/calendar.rs`, `time.rs` | `calendar/kinds.rs` (forwards keys to its calendar); the time list is an autocomplete popup | the field's own style | `calendar/model.rs` |
| List, tree, data grid | `ui/collections.rs`, `ui/collections/` (the grid and its cells are widgets) | `tree/collection_input.rs`, which reads the `Collection` and `CollectionRow` controls; the grid's scrollbar in `tree/scrollbar_input.rs` | built from ordinary nodes | `collection.rs` |
| Docking | `widgets/dock.rs` | `widgets/dock.rs` (a float's grip and resize corner); dragging a tab to another group, the drop targets and floating windows in `tree/dock_input.rs`, which reads the `Dock` and `DockGroup` controls | built from ordinary nodes; the drop preview in `tree/dock_input.rs` | `dock.rs` |
| Text area, code editor | `ui/text_area.rs` | `tree/text_area_input.rs` | `tree/text_area_input.rs` (`paint_text_area`) | `text_area.rs`, `document.rs` |
| Rich text editor | `ui/rich_editor.rs` | `tree/rich_editor.rs` | `tree/rich_editor.rs` (`paint_rich_editor`) | `rich_editor.rs`, `rich_document.rs` |
| Property grid | `ui/property_grid.rs` | the controls it is built from | built from ordinary nodes | `property_grid.rs` |
| Toasts | `ui/toasts.rs` | `tree/toasts.rs` | built from ordinary nodes | `toast.rs` |
| Tabs | `widgets/tabs.rs` | `widgets/tabs.rs`; the strip's scrolling and its edge buttons in `tree/scrolling.rs` and `tree/scrollbar_input.rs`, shared with the dock | built from ordinary nodes; a tab's icon in `tree/paint.rs` (`paint_lead`) | `widgets/tabs.rs` |
| Split panes | `widgets/split.rs` | `widgets/split.rs` (the divider's drag, keys and the number assistive technology sets) | built from ordinary nodes; the divider's fill, `WidgetKind::background`, in `widgets/split.rs` | `widgets/split.rs` |
| Checkbox | `glassmere-widgets/src/checkbox.rs`; the control, which the text area's find bar declares too, in `widgets/checkbox.rs` | presses and keys through the node's handler | `widgets/checkbox.rs` | none |
| Slider, range slider | `glassmere-widgets/src/slider.rs` | the press and drag on the track in `tree/slider_input.rs` (drag, keys and actions, through `WidgetKind::set_number`, which snaps the number) | `glassmere-widgets/src/slider.rs`; a range slider's track in `tree/control_paint.rs` | none |
| Colour picker, colour button | `glassmere-widgets/src/color.rs` | the sliders, buttons and text field it is built from | built from ordinary nodes | none |
| Radio, switch, progress, spinner, collapsible section | `glassmere-widgets/src/<name>.rs` | presses, Enter and Space through the node's handler; a collapsible section's arrow keys are its own `WidgetKind::key`; a radio set's Tab stop and arrow keys in `tree/focus_input.rs` and `tree/control_input.rs`, found through `Node::radio` | `glassmere-widgets/src/<name>.rs` | none |

Built-in widgets are declared through `WidgetKind` (`src/widget_kind.rs`), a trait the kernel calls to paint a widget, describe it and let it answer input. A widget is declared as `Control::Widget(Box<dyn WidgetKind>)` on a node of `Kind::Widget` and keeps its builder, its declaration and its paint in one file; it sees the kernel only through the context each hook is given: `PaintCx` to paint, `InputCx` to answer input (send an update, repaint, close a popup, keep state on its node between declarations) and `NodeRef` to read its own nodes.

The kernel names no widget on `Kind::Widget`: it reads each fact from a hook. `role` says what the widget is to assistive technology, and a pressed role (`Button`, `Link`, `Checkbox`, `Radio`, `Tab`, `MenuButton`, `MenuItem` or `Option`) makes the node activatable by a click and by the `Activate` action, and by Enter and Space when the widget is also a `focus_stop`; `Role::Radio` puts it in the radio set of its parent, which is the `Kind::Widget` nodes there with that role. `focus_stop` makes it a stop of the Tab order. `flags` says that its text is measured and placed as a label's (`TEXT_LEAF`), that it holds the value of a form field (`TAKES_VALUE`), that assistive technology reads it as a switch (`SWITCH`) and that it is a handle dragged with the pointer or the arrow keys (`HANDLE`). `lead` is the room before its text, `background` what fills its box in the state it is in, and `name` what the inspector calls it. `press`, `drag`, `key` and `take_number` answer input, and the kernel offers a key to the `key` hook of every focused, enabled `Kind::Widget` node.

The self-contained widgets live in the `glassmere-widgets` crate, where they are methods of the `UiWidgets` trait on `Ui` (a crate cannot add inherent methods to another crate's type). That crate reaches the kernel only through `glassmere_core::kernel`, a hidden module that re-exports the element and control types, the `WidgetKind` hooks and the few `Ui` methods a widget declares itself with. It is not a stable interface, but the API snapshot records it, so a change shows in review. They are the radio button, switch, progress bar, spinner, collapsible section, check box, sliders, colour picker, calendar, date picker and the typed date and time fields.

What stays in the kernel has a `Kind` of its own, for one of these reasons:

- Layout, scroll and structure: `Column`, `Row`, `Grid`, `Container`, `FocusScope`, `Scroll`, `Split` and `SplitRow`, `Tabs`, `TabList` and `TabPanel`, `Dock`, `DockGroup` and `DockFloat`, `Dialog`, `Toasts` and `Toast`, `ContextArea`, `GestureArea`, `EventArea`, `Memo`, `Image` and `Popover`. The kernel lays them out, clips, hit-tests and scrolls them, and they have no facts of their own to hand over.
- Text leaves and editors: `Label`, `Button`, `Link`, `Choice`, `MenuButton`, `ComboBox`, `Tab` and `RichText` are measured as text and styled by hover and press, and `TextInput`, `TextArea`, `CodeEditor` and `RichEditor` keep a caret, a selection, an input method and undo on the node.
- Engines whose state is on `Context`: the popup engine of combo boxes, menus and autocomplete lists (`Popup`, `PopupState`); the collection engine (`Collection` and `CollectionRow`: virtual rows, selection, the grid's cell editing (typing on a text or number cell starts an edit with the typed text; a choice cell opens its editor without it, and a bool cell starts none), filters and timers); drag and drop (`DragSource` and `DropTarget`); and dragging a dock panel between groups, which like drag and drop is a window-wide interaction that paints over everything.
- The numeric track, `Slider` and `RangeSlider`: one engine shares the track's geometry, its right-to-left mirror, the range slider's hand-over between its two thumbs, the form field's note on both of them and the snapping of a number. A widget supplies the value, the range, the step and its paint through `numeric`, `set_number` and `paint`. No widget needs the track opened up yet, so it is not.
- `Divider`, the data grid's column sizer: pointer only, no focus. A split pane's divider is a `Kind::Widget` with `WidgetFlags::HANDLE`.
- `Custom`, the leaf of `Ui::widget` and `Ui::custom`: the application draws it and takes its input itself.

Of the widgets of `glassmere-widgets`, the check box is the one whose control is in the core, in `widgets/checkbox.rs`, because the text area's find bar and the property grid declare it and the core cannot depend on `glassmere-widgets`. It is a `Kind::Widget` and is read through the same hooks as the rest. The builders over the engines stay in the core, as inherent methods of `Ui`: lists, trees and the data grid, the text area, code editor and rich editor, and the dock with the widgets it is built from, tabs (whose strip scrolling the dock shares) and split panes, as well as the property grid, which is built from split panes. Moving them out would split one widget between two crates, and the core's hit-test, scrolling and paint tests use them as fixtures.

To add a built-in widget, add it to `glassmere-widgets` with a method on `UiWidgets`, a test in `crates/glassmere-widgets/tests/` that drives it through `Context` and the core's `tests/support`, which those tests include with `#[path]` (`glassmere-testing` depends on `glassmere-widgets`, so `Harness` tests live in the crates above it), and an example. [Extending the framework](extending.md) has the steps, in order, for this and for a style property, a renderer primitive, a platform request and a message string, and records why the code is built as it is. A widget that needs none of the kernel's private state is better written the way a third party would, with `Ui::widget` and `CustomWidget`; `examples/dial-widget` is one.

## Messages and batches

Each widget that sends something is declared with the message, or the function building it, that it sends. Reconciliation keeps that handler in a slot of the node, outside the element, so comparing elements never touches it. Input taken between frames is queued against the node it landed on; `AppDriver` resolves the queue through the handlers into messages, delivers the batch to `App::update` together with whatever tasks, channels and effects answered, and then declares, if the view is due. A view therefore runs at most once per batch and reads state that is already up to date, and it does not run again inside its own batch: what it asks for with `Ui::request_redraw` is answered by the next frame. A key, text or press for what the input before it leads to (a field after its Enter, a menu that was just opened, a command picked from one) waits for the declaration that brings it, and the input after it waits too, so that it arrives in order; `Context::event_waits` in `tree/events.rs` has the cases, and the desktop host catches up before it reads a key. The repeats of a held key are dropped instead of waiting, and a shortcut that no command has, a pinch and a rotation go to the host at once. `FrameStats::messages` counts what a batch delivered and `FrameStats::declared` whether the view ran.

What `update` asks of the framework goes through `Effects`: clipboard, focus, file dialogs, toasts, notifications, theme, localisation, windows, tasks and channels. Requests that answer later answer with a message. Hosts call `AppDriver::frame` (or `batch` and `declare` for several windows); `glassmere::run` is that loop on winit, and `Harness::app` is it with no window. [Hosts](hosts.md) lists what a host calls and answers, turn by turn.

## Declaration and reconciliation

`AppDriver::declare` builds a temporary declaration using `Ui`; `Context::run` does the same for a view with no `App`, which tests use for layout. Existing children are matched by key within their parent and by kind; a `Kind::Widget` node is also matched by the Rust type of its widget, so a widget of another type under the same key is a new node, with none of the old one's hover or focus. A child is looked for first where it was last time; only when one is not there is a hash index of the children not yet matched built, so identity lookup stays linear over a sibling declaration rather than quadratic. A new widget's key is checked against the siblings declared before it by comparing it with each of them while there are at most eight and, past that, through a table of the hashes of their keys, so that check stays linear as well. Property comparisons determine which subsystems need work. Removed subtrees leave both the UI tree and Taffy; focus is cleared if its target disappears or stops being focusable (a disabled widget, say), and capture if its target disappears or can no longer take the pointer.

A widget without an explicit key is identified by its call site: the source location of the call to the `Ui` method that declared it (every `Ui` method that declares a widget is `#[track_caller]`), and how many siblings that same location declared before it. A widget declared conditionally therefore does not shift the identity of the siblings after it; only repeats of one location, such as a loop body, are told apart by order, and those want `Ui::keyed` when they can be inserted, removed or reordered. A helper function of the application's that declares widgets can take `#[track_caller]` too, so its widgets are identified by where the helper is called. Explicit keys and call-site keys occupy separate namespaces.

`Ui::region` is a column whose `Region` says the same of itself and everything inside it: `hovered` while the pointer is over its children or its own empty area (not through a dialog or anything else that covers it), `focused` while the keyboard is on it or inside it, popups and popovers anchored inside included. It follows the same rules as a `Response`, and a move from one child to another is no change. `Ui::focus_from_keyboard` says whether the last input that could move focus was the keyboard.

An event area can send the same as messages: `AreaBuilder::on_hover` is told `true` when the pointer enters the area, anything inside counted, and `false` when it leaves, the window or the pointer included, and when content moves from under a resting pointer. An area that is removed sends nothing, and a finger does not hover.

A click produces the button's message once per activation. A `Response` has `hovered`, `pressed` and `focused`, read from the retained node as it stands when the view runs, so a widget declared for the first time reports none of them. Reading one tells the framework that the view depends on it, and a change in it declares the view again. The declaration that follows such a change can move the hover or the focus itself, as a popover shown for a focused field does: that alone does not declare the view once more, since the two could go on without end, and the next declaration reads where they are.

`Ui::component` gives an application-owned `Component` a stable parent/key scope and maps its messages into the parent's. The framework does not store opaque component state. `Ui::widget` accepts a leaf's intrinsic size, local scene primitives and semantic metadata, and its `on_event` turns the events that reach it into messages; `Ui::custom` is the simpler leaf that sends one message when activated. Clip stacks must balance inside a leaf.

## Invalidation

| Change | Work requested |
| --- | --- |
| No property or input change | Reconciliation only |
| Color / radius / hover / pressed state | Affected paint chunks and ancestor caches, then scene flattening |
| Focus | Scene and semantic update flags |
| Text or font size | Text measurement, scene, semantic flags; layout only if measured size changes |
| Width / height / padding / gap / grow | Layout and scene |
| Child creation / deletion / reorder | Tree, layout, scene, semantic update flags |
| Viewport resize | Layout and scene |
| Scroll offset | Bounds, clips, paint and semantics; no Taffy layout request |
| Theme switch | Paint caches dropped and scene repainted; layout only if the resolved fonts change |
| Inherited color change | Paint of every descendant without its own value |
| Inherited font change | Re-measurement and layout of descendants without their own value |

Dirty flags aggregate subsystem work at context level. Taffy retains per-node layout caches and marks ancestors dirty when node inputs change. Paint uses shared subtree chunks: invalidation walks ancestors, while clean chunks are reused without regenerating descendants. Each node's own commands are stored once in the chunk tree rather than duplicating flattened scenes at every ancestor. The renderer-facing flat scene is written over the last one when painting changes, copying the commands of chunks that were regenerated or moved and leaving the others where they are, and a view that runs still declares every widget it names, apart from the content of a `Ui::memo` that is kept. Counters distinguish root layout requests, newly painted nodes and reused cache roots.

`Context::damage_regions` reports conservative logical damage from the latest frame, as at most eight rectangles; changes that overlap or lie within 8 logical pixels of each other share one. Changes include old and new bounds, removed content and interaction decoration. A host doing several declarations before presentation must accumulate damage across them. The desktop host hands the damage to its renderer for a frame whose scene was rebuilt, when the renderer's last frame was this window's and no inspector overlay has changed; otherwise it passes none, which means the whole surface.

## Layout and text

All core geometry uses logical pixels. Styles offer auto, pixel and percentage sizing with min/max bounds and aspect ratios, padding, margins and borders (one value or per side), gaps, flex growth and opt-in shrinking, plus cross-axis alignment and main-axis distribution. Rows lay out horizontally; columns and containers vertically; grids place children into `Track` templates with implicit tracks and explicit `GridArea`s. Children do not shrink by default. Content exceeding a box is clipped, unless its style sets `unclipped`.

Scroll nodes retain an offset and range on each axis. Bounds propagation subtracts each ancestor's offset before computing paint, hit-test and accessibility geometry. Offsets clamp when content shrinks. Wheel input chooses the deepest viewport under the pointer and propagates to ancestors at a boundary. Tab and accessibility focus reveal the target through scroll ancestors; arrow/page/Home/End keys scroll the focused viewport or its ancestors, unless the focus is in a focus scope that asks for arrow navigation, where they move the focus and the focus reveals itself. Scrollbar thumbs can be dragged, and a press on the track pages until the thumb reaches the pointer. A thumb, a grid's sideways one too, is never shorter than 32 px, however long the content. Virtualization belongs to the collections, not to scroll nodes.

The renderer's `TextSystem` supplies shared cosmic-text buffers for measurement, glyphon painting and caret/selection geometry. Cache keys include text, family, size, weight, italic and wrapping width. Wrapped leaves are measured through Taffy's available content width; unwrapped text still uses intrinsic-size comparisons. Generic families resolve to installed system fonts. Buffers referenced by the current scene survive renderer preparation. The core's synthetic measurer is intentionally separate and only intended for tests.

Single-line text fields retain boxed editor state with grapheme boundaries, selection, composition, horizontal reveal and bounded undo/redo. Edits are queued on the field and sent as the field's message in the next batch. The host translates native keys, clipboard commands and IME events into core operations, enables IME only for the focused text field and initializes clipboard access lazily. Window reactivation restores a surviving control's focus; a press held down or an IME composition under way when the window was deactivated is not resumed.

Combo boxes and menus declare an absolute popup subtree under their retained owner. One of more than 100 items declares only the rows in view and the highlighted one, and leaves the room of the others free (`Ui::popup_rows`). Painting and hit testing visit the active popup after normal content; its viewport is constrained to the window. Wheel input targets the popup before underlying scrollers. Accessibility publishes popup panels as root children with an owner-controls relationship, so intermediate scroll containers do not hide overlay choices. The highlighted option receives accessibility focus. Platform limits and the editable-text accessibility contract are in [limitations](limitations.md).

## Collections, commands and drag

Collections separate application identity from widget identity. A `ListModel` answers by index and by `ItemId`; the framework never stores item data. Each declaration asks the model for the realized range only: a spacer before, one `CollectionRow` group per visible item keyed by item ID, and a spacer after, so a million-row list keeps a few dozen nodes. The rows of a list or tree share one height unless the model keeps a `RowHeights`, a prefix-sum index it patches where its data changes (a grid's rows always share one): the offset of a row and the row at an offset then cost O(log n), and the spacers, the scroll range, revealing a row and the Page keys read it instead of multiplying by the fixed height. `ListState` owns selection, a reveal request and the scroll offset. Keyboard, pointer and accessibility input queue `CollectionInput` on the owner node, which the collection's handler turns into `GridMsg` messages. A grid applies them with `GridState::apply`; for a list or a tree, the application reads the message and updates its `ListState` (`select`, `reveal`) itself. Trees are lists whose model keeps a visible order and patches it on expansion: opening or closing an item works out only the rows under it; grids add a header row of sort buttons and per-cell semantics.

Commands attach a `Shortcut` to an ordinary button. `Event::Shortcut` searches enabled command nodes, honors `while_editing`, and activates the match through the same path as a click, so it sends the button's message. While a menu, a drop-down list or a date picker's calendar is open, no shortcut is a command's: the event is not taken, so the host delivers the key press, and the popup answers it or drops it. The suggestions of a text field hold back only the keys they use without Ctrl, Alt or Super (Shift only with Tab), and the field goes on taking text. Popovers and dialogs do not do this, and a command on Escape wins over them. While a modal dialog is open, `Event::Shortcut` and `Event::Command` leave out the commands beneath the top modal dialog, in the content and in the layers below it: such a command is left alone, an `Event::Command` with no other match is not handled, and an `Event::Shortcut` goes on to the focused widget as for any chord no command is bound to. What the dialog holds counts, and so does every layer above it: the menus and popovers opened from it hang off their anchor in the tree, and a dialog declared inside it or after it is a later root child. The declaration that brings the dialog closes a menu opened behind it before it appeared. Declaring two enabled commands with one shortcut in one scope is a misuse, since silent precedence would hide the conflict: a debug build panics, a release build reports it (see [the stability note](api-stability.md)).

Drag state is retained in the context. A pointer press on a `DragSource` records a candidate; movement past the threshold activates it, clears capture and marks eligible `DropTarget`s. Release over a target queues a `ControlUpdate::Drop`, which the target's handler sends as its `on_drop` message. The source's `on_drag_end` message is sent only for a drag that a host handed to the operating system, when it ends (`Context::finish_exported_drag`). Space/Enter and the `StartDrag`/`Drop` actions reuse the same path. `Event::DropAt` lets hosts inject external payloads at a logical point; successive file drops for one target merge.

`run` keeps one wgpu device, renderer and clipboard for every window an `App` opens with `Effects::open_window`, each with its own `Context`, focus and IME target, and all of them feeding one `update`. Windows created after the first share the device through `WindowState::sharing` and must present with the same surface format. `Effects::channel` builds a bounded mailbox whose sender wakes the loop after each message it queues.

## Styling

`Style` is per widget; `Theme` is per context. Text properties on a style are optional and resolve during reconciliation from the parent's `ResolvedText`, whose root values come from the theme, so the resolved values are what measurement and paint use and what the inspector reports. Resolution is compared like any other property: a color difference marks paint, a font difference marks text and, when the measured size changes, layout. Backgrounds default per widget kind to a theme token, and interaction states pick theme tokens first and then the style's `StateStyles` overrides, so state changes stay repaint-only.

Named classes live in a `StyleSheet` on the context. The text format is line-based with no dependencies; tokens overlay whichever theme is active so an OS light/dark switch keeps an application's accent. The host installs a configured sheet at start and polls its modification time and size, keeping the last good sheet when an edit fails to parse.

## Tooling boundary

The kernel exposes facts, not views. `Context::snapshots` gives parent-first snapshots of the nodes, and `Context::details` gives one node's key, kind, text, style, resolved text properties, the `Dirty` flags the latest declaration changed on it, and whether its paint chunk was regenerated. `FrameStats` carries a frame counter and CPU durations for the declare, layout and paint phases, and both the core and the host emit `tracing` spans (`glassmere.declare`, `glassmere.layout`, `glassmere.paint`, `glassmere.frame`, `glassmere.render`) for external profilers.

`glassmere-testing` drives a `Context` with the synthetic measurer through the same event and action paths as the host, finds nodes by key path or accessible label, and renders deterministic text snapshots of the tree, layout, accessibility and scene. `glassmere-devtools` holds the per-window `Recorder` (frame and event ring buffers) and the inspector model and views, which are ordinary `Ui` declarations. The host captures a model from the inspected window before the inspector window declares, then applies the inspector's selection overlay, focus requests and CSV export to the target. Single and multi-window hosts share one desktop loop, so the inspector is just another window with a `Send`-free view.

## Input and presentation

Focus scopes and dialog layers keep a small retained state: the last focused child and what had the focus before the scope was entered, the latest first. Tab traversal runs inside the innermost trapping scope (a `FocusScope` with `trap`, or a modal dialog), entering a scope lands on its remembered child, and when a restoring scope is removed, interaction repair hands focus back to the first of the recorded nodes that is still there. Dialog layers are declared anywhere but appended as the last root children, so they paint over content and win hit testing; a modal layer is itself a hit target (the scrim) and blocks wheel input and commands to anything beneath it. The edges of `Ui::resize_frame` go after the dialogs, so the window can be resized while one is open, and the toasts go last. After each declaration the context moves focus into the top modal if it is elsewhere; only a dialog that floats above it keeps a focus it was given since. What asks for the focus beneath a modal dialog that has it is recorded the same way, and has the focus once the dialog is gone.

Besides dialog layers and the toast stack, overlays come in three shapes. Combo, menu and context-menu popups share one `PopupState` (owner, highlighted item, optional pointer anchor and the focus to return to); the panel is the owner's first child and is painted and hit-tested after everything else. Popovers are `Kind::Popover` children of their anchor widget: any number may be open, each is painted after content and hit-tested before it, and a press outside a popover and its anchor queues its dismissal. One whose anchor lies beneath a modal dialog is painted beneath that dialog, and the pointer neither reaches nor dismisses it while the dialog is open. Taffy measures only a node without children, so an anchor sized by measuring (text, a custom widget, an image) that holds a popover or a popup is measured through a leaf of its own that goes in front of the overlay in its layout children (`Declaration::measures`), and only while it holds one. Tooltips are not nodes at all: the context tracks hover and keyboard-focus dwell against a host-supplied clock, reports `next_wake` so the loop can sleep until the tooltip is due, and appends the tooltip primitives after all overlays when painting.

Hit testing follows reverse paint order and intersects ancestor clips. Disabled buttons cannot receive focus or activation. Pointer press captures the target; release activates only if the pointer is still over that target. Leaving the window clears hover but preserves capture until release or cancellation. Tab and Shift+Tab traverse the enabled focusable widgets in declaration order. Enter and Space activate on matching key release (a link answers Enter only); repeats do not queue extra activation. Escape cancels a press; losing window focus clears interaction state.

The winit host requests frames for input, viewport changes, exposure, surface recovery or messages from tasks and channels. Each sender wakes the loop after queueing its message; an atomic pending flag coalesces requests onto a winit event-loop proxy. The loop sleeps between events, and handles reject calls after shutdown. Pointer and wheel input use logical coordinates. The renderer receives physical size and DPI. The host skips zero-sized targets, waits on occlusion and delays timeout retries.

Graphics initialization tries one compiled backend per attempt, in Metal / Direct3D 12 / Vulkan / OpenGL order, filtered by platform support and an optional `WGPU_BACKEND` restriction. Each attempt requests a surface-compatible adapter and a device and configures the window's surface (a surface wgpu refuses, as on some virtual or remote displays, fails the attempt), and failed attempts are dropped before continuing. An explicit `GraphicsBackend` overrides the environment and is the only graphics API tried; if it cannot start, the window falls back to the CPU renderer like any other. This avoids eagerly initializing unused driver stacks. The order favors the native APIs on macOS and Windows and Vulkan on Linux; it is not a guarantee that the first backend has the smallest footprint on every driver.

`GraphicsOptions` defaults to compact 4 to 16 MiB allocation block hints, 4,096 non-sampler resource bindings and a desired maximum frame latency of one. The binding limit avoids a large up-front Direct3D descriptor heap; it counts GPU bindings, not widgets. Compact allocation and shorter queues favor small event-driven UIs and can trade allocation/throughput headroom for memory savings. Applications can change these options, including selecting wgpu's `MemoryUsage` preset with `GpuMemoryPolicy::Balanced`. Actual allocation and queue behavior depends on the backend and driver.

Scenes preserve painter order, including quads that cover earlier text. Nested rectangular clips apply to both quads and text. Adjacent text areas share a glyphon renderer even across clip commands, retaining each area's bounds; a painted quad ends the batch. A spare pool avoids churn when small sections appear and disappear, retaining at most 16 inactive text renderers. Quad vertices use one growable GPU buffer and reusable CPU storage.

The host latches scene invalidation until rendering succeeds, including across surface timeouts and recreation. `Renderer::render_cached` reuses prepared draws on exposure redraws when scene, target size and DPI are unchanged. Ordinary `render` always prepares. Changed scenes upload into retained buffers. The wgpu renderer keeps a canvas texture so a damaged frame redraws only its rectangle; quad buffers and CPU vector capacities retain their high-water allocation, and glyph/font/paint caches also contribute to memory use.

## Threads, panics and failures

The application runs on one thread, the one that runs the host's event loop: `App::init`, `update` and `view`, every handler and widget callback, the function that turns a job's result into a message, and drawing. `Context` holds `Rc`s, and `App` and its message are `'static` without being `Send`. There is no async executor. The framework's own code starts the threads in this table and no others (the libraries it uses may start theirs), and `Effects::spawn` is how an application starts one through it.

| Thread | Started by | What runs on it |
| --- | --- | --- |
| `glassmere-task:<key>` | each `Effects::spawn`; `Tasks::spawn` names its thread `glassmere-task` | The job, a closure that is `Send + 'static`. What it sends goes through a bounded mailbox, wakes the UI thread and reaches `update` as a message. |
| `glassmere-image` | the desktop host, with the `images` feature, at the first image file a view asks for (`glassmere_image::Loader`) | Decoding, one file at a time, and then the callback that requests a redraw. The UI thread takes the result. |
| `glassmere-file-dialog` | the desktop host on Windows, for each `Effects::choose_files` | Showing the dialog, with its message loop, until it closes. The answer wakes the loop and is taken on the UI thread. |
| `glassmere-instance`, `glassmere-instance-read` | the desktop host, for `AppOptions::single_instance` | Listening for a later start of the application, and reading each connection on a thread of its own. The arrival is posted to the event loop and handled on the UI thread. |
| `glassmere-gsettings`, `glassmere-motion-read` | the desktop host on Linux and the BSDs | Asking `gsettings` for the reduced-motion, high-contrast and text-size settings, and reading its output. A changed answer wakes the loop. On Windows the host asks the system on the spot, on the UI thread. |

What crosses threads is `Send`, and `crates/glassmere/tests/send_bounds.rs` checks it at compile time for `Image`, `Clip`, `TextDocument`, `Cancel`, `TaskSender` and `MessageSender`. The error types `CoreError`, `RunError`, `RenderError`, `ImageError` and `IcuError` are `Send + Sync`, each with a test, and `WidgetKind` requires both. The function that makes a message from a job's result is `Fn(T) -> M + 'static`, since it runs on the UI thread. A thread the OS cannot make is logged, and the job ends without running; `Loader::new` panics instead, which its `# Panics` says.

| Where it panics | What happens |
| --- | --- |
| `update`, `view`, a handler, a widget's callback, or the function that makes a message | The panic unwinds through the host's event loop and ends the program unless the application catches it around `run`. An `App` or `Context` that a panic interrupted is not promised to be consistent. [API stability](api-stability.md#what-a-panic-does) has the text. |
| A job | It ends as if it had returned, and the panic is logged as an error on the `glassmere::diagnostics` target. A job that has to report a failure catches it and sends it. |
| An image decoder, on a hostile file | `ImageError::Panicked` for that file. The callback a `Loader` is given is caught too, so the worker goes on. |
| A misuse of the API, such as two siblings with one key | A panic in a debug build; in a release build the misused node is left out and a `DiagnosticKind::Misuse` is recorded ([extending](extending.md#a-misuse-panics-in-debug-and-recovers-in-release)). |
| A kernel invariant | A panic that names the node and the caller, from `live_mut`. It is a bug in the kernel. |

Failures that are not panics are reported where they are found. `run` returns a `RunError` for the event loop, the window or the graphics stack. A lost graphics device is answered by a new device, and by the CPU renderer when that fails ([limitations](limitations.md#rendering)). A watched file that cannot be read keeps its last good content, and `Context::watch_error` has the reason; a stylesheet edit that does not parse keeps the last good sheet. Clipboard calls run on the UI thread, as file dialogs do outside Windows, and report little back, and a notification is posted from a thread of its own and reports nothing, which [limitations](limitations.md#windows-and-docking) lists.

## Kernel invariants

What the kernel relies on, from the comments in `crates/glassmere-core/src/tree.rs` and `tree/`. A change that breaks one of these breaks code that does not mention it.

- The root is never removed. A node id the kernel took from the tree in this frame, the parent of a live node and the root are in the node map, and `live_mut` (`tree/node.rs`) is how the code takes one to change: a missing node there is a kernel bug. An id from outside, held by an application or sent by assistive technology, may be stale. `Context::node` returns an `Option`, and `Context::action` ignores a removed node.
- Nodes are created, removed, and given a kind, style, children or an editor only while a declaration reconciles. The lists that `prepare_controls` stores from one walk over the nodes (`Preparing` in `tree.rs`) hold because of that; whatever else starts to change nodes has to drop them (`Preparing::valid`). The same goes for a node's style, which changes only in a declaration.
- Every node's Taffy layout id is in the Taffy tree from the node's creation to its removal, which is why the calls into Taffy on a node are `expect`ed (`TAFFY_NODE`).
- A node in the map is not always in the tree. A dock panel whose tab is not selected stays parked, with its whole subtree and no parent, so that its state is there when the tab is selected again. Code that scans the nodes asks `attached` (`tree/focus_input.rs`) before it focuses, presses or runs a command of one.
- A node is cached by its `paint_cache` alone. `spare_chunks` holds old chunks only to be written over, and nothing reads it to tell whether a node is cached. The number of a scene assembly starts at 1 and is raised before each, so 0 marks a chunk that is not yet in a scene.
- An overlay is not a node, so nothing invalidates it: the frame in which one appears, moves or goes names its own rectangle for damage (`PaintState::painted_overlays`). Damage is at most eight rectangles.
- `PaintState::clips_valid` says whether every clip was cut from its parent's by the last `refresh_bounds` and no node has been given another parent since. Adopting children and removing a node clear it.
- What a node sends is a slot in the handler slab of the `App` that drives the context, kept on the node and not in the `Element`, so comparing elements never touches it.
- A `Memo` container that is not declared again keeps the children it has, and its subtree is not visited. What its content declares outside that subtree is not kept: whatever hands on a layer, a title bar, a drawn menu, a file or an observed store raises `HostOutbox::outside`, and so does what is declared from scrolling or layout (a virtual collection, a property grid, a text area, `Ui::responsive`) and `Ui::request_redraw`; a memo whose content raised it is declared every frame. What goes only by its own size (a custom widget, a split, a dock with floating groups) has the memo around it declared again when layout changes that size.
- A view that reads a node's hover or focus is declared again when that changes (`Node::observed`); a change in anything it did not read only repaints.

## Long functions

`clippy.toml` limits a function to 100 lines. The functions that were longer when the limit came in carry `#[expect(clippy::too_many_lines, reason = "to be split, see docs/architecture.md")]`; the `expect` fails the build once a function is short enough, so each one is removed when its function is split. Most are one flat `match` over event or node kinds, one declaration of a gallery (`view` in an example) or one long test scenario. Split a function by lifting each arm or section that reads and writes the same few values into a helper next to it. New code is split, not excused.

## Accessibility boundary

The desktop host creates its AccessKit adapter before showing the window, forwards window events to it, and lazily generates platform trees while accessibility is active. Platform nodes retain the exact core IDs and hierarchy, physical bounds, roles, names/text, disabled state, supported actions and focus. Scroll ranges use the same coordinate scale. Full updates remove stale nodes via the current parent/child graph. DPI changes refresh semantic bounds independently of logical scene changes.

Native activation/focus/scroll requests enter `Context::action`, including validation of disabled and removed targets; activation uses the same input queue as pointer/keyboard input, so it sends the widget's message. Semantic updates occur before surface acquisition, so occlusion or presentation timeouts do not suppress them. The root, each scroll container and each node that publishes text runs mark their platform node as clipping its children. The PowerShell scripts under `scripts/` drive Windows UI Automation against this bridge. What has and has not been checked on each platform, screen readers included, is in [limitations](limitations.md).

Related: [extending](extending.md), [state](state.md), [styling](styling.md), [text](text.md), [hosts](hosts.md), [platform](platform.md), [renderers](renderers.md), [performance](performance.md), [accessibility](accessibility.md).
