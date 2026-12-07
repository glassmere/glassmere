# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html). Before 1.0 a breaking change raises the minor version; see [API stability](docs/api-stability.md).

## [Unreleased]

### Added

- The find bar (captions, options and result counts), the rich editor's toolbar tooltips, the dock's panel menu, the drag actions read by assistive technology and the default names of lists, editors and property grids are built-in messages (`glassmere-find-*`, `glassmere-replace*`, `glassmere-rich-*`, `glassmere-dock-*`, `glassmere-drag-*`, `glassmere-list-items`, `glassmere-editor`, `glassmere-rich-editor`, `glassmere-properties`) with Czech and German translations, where they were English only. The English is unchanged. See "Localization" in [text](docs/text.md).
- [Extending the framework](docs/extending.md): the files to change, in order, to add a widget, a style property, a renderer primitive, a platform request or a message string, and short records of why the code is built as it is.
- `AppOptions::stylesheet_text`: a stylesheet compiled in with `include_str!`, installed at start when `AppOptions::stylesheet` is not set or its file is missing, so that a release binary copied to another machine keeps its look. A program that builds `AppOptions` without `..AppOptions::default()` needs `stylesheet_text: None`. A file that exists wins and keeps its hot reload. The app template and the book now pair the development path with the compiled-in text, as a path made with `env!("CARGO_MANIFEST_DIR")` is only there where the program was built. See "Stylesheets" in [styling](docs/styling.md).
- `App::close_requested(window, effects)` and `App::exiting()`. The first is asked when the user or the OS closes a window (its close button, Alt+F4, the close button of an `AppBar`) and returns `false` to keep it open, as Qt's `closeEvent` does when it ignores the event; the main window is `None`. A close `update` asks for itself, with `Effects::close_window` or `window_command(WindowCommand::Close)`, is not asked about. The second runs once when the event loop ends, after the last window. A host asks with `AppDriver::close_requested`. See "Windows" in [platform](docs/platform.md).
- `Theme::popup_border` and `Theme::shadow`, with the tokens `popup-border` and `shadow`: the edge and the shadow colour of what floats over the window. A program that builds `Theme` without `..Theme::dark()` or another theme needs the new fields.
- A built-in icon set. `glassmere::icons` has 83 icons from [Lucide](https://lucide.dev) (ISC licence, kept in `crates/glassmere/icons/LICENSE-Lucide.txt`) for files, editing, navigation, states, media, text formatting and the rest, each a function such as `icons::save()` that returns the same `Icon` every time it is called, so it can be called in the view; `icons::ALL` lists them by name. Needs the `images` feature, which is on by default. See the [widgets guide](docs/widgets.md).
- Typed dates and a time field. `Ui::date_input` is a date field that can be typed in the locale's short form or as `2026-09-21`, beside a button that opens the calendar of `Ui::date_picker`; `Ui::time_input` and `TimeInput` take a time of day typed as `14:05`, `1405` or `2pm`, and list the day's times a step apart as the user types. Both send `Option`, so clearing the field sends `None`. `Time::new` builds a checked time. The calendar button's name is the built-in message `glassmere-date-calendar`. See the [widgets guide](docs/widgets.md) and `examples/dates.rs`.
- A colour picker. `Ui::color_picker(ColorPicker::new("Accent"), color, on_change)` has swatches, hue, saturation and brightness sliders (and opacity with `ColorPicker::alpha`), a preview and a hex field that keeps half-typed text, as Qt's `QColorDialog` and GTK's colour chooser do; `Ui::color_button` is a swatch that opens it in a popover. Every part is keyboard-reachable and named for assistive technology, and the names are built-in messages (`glassmere-color-hue` and the like) with Czech and German translations. See the [widgets guide](docs/widgets.md) and `examples/theming.rs`.
- Form fields. `Ui::form_field(FormField::new("Email").required(true).help(..).error(error), |ui| ..)` puts a label over a control and a line under it: the help, or the error in the theme's `danger` colour with the control outlined, as Qt's `QFormLayout` rows and the web's `<label>` and `aria-invalid` do. The control is named by the label when it has none of its own, described by the error or the help, and reported to assistive technology as invalid and required; `NodeSnapshot` has the new `invalid` and `required` fields, and its `description` is the field's error or help before the tooltip. The application decides when a value is wrong and passes the message. See the [widgets guide](docs/widgets.md) and `examples/controls.rs`.
- Toolbars and status bars. `Ui::toolbar` is a strip of `Ui::tool_button`s and `Ui::tool_separator`s, reported as a toolbar, where the arrow keys move between the buttons; a tool button is its `Command`'s declaration, so the shortcut and a menu pick reach it, shows the command's icon alone with the label as its name and tooltip, and draws a `checked` command as a pressed toggle. `Ui::status_bar` is the strip along the bottom of the window. `Role::Toolbar` and `Role::StatusBar` are new; `Role` is `#[non_exhaustive]`. See the [widgets guide](docs/widgets.md) and `examples/editor.rs`.
- Single-instance applications. With `AppOptions::single_instance`, starting the application again hands the new start's arguments to the running one, which brings its main window to the front and is told with `App::launched_again(Launch)`; the new start ends before it opens a window, as with Electron's `requestSingleInstanceLock` or Qt's `QtSingleApplication`. `Launch::files` are the arguments that name files, made absolute against the new start's directory, so a file double-clicked while the application runs opens in it. Works on Windows, macOS and Linux through a per-user lock file and a loopback port guarded by a random token. See "Starting" in [platform](docs/platform.md) and `examples/application.rs`. A program that builds `AppOptions` without `..AppOptions::default()` needs the new field.
- The view follows the size of text the user chose for the whole system: Windows' Text size and GNOME's text scaling factor. As in Chromium and Electron, the whole view grows with it, so layouts still fit. `AppOptions::follow_system_text_size` (on by default) turns it off. An application that runs where that setting is above 100% draws bigger than before. See "Windows" in [platform](docs/platform.md). A program that builds `AppOptions` without `..AppOptions::default()` needs the new field.
- App-wide zoom. `Effects::set_zoom(zoom)` draws every window's view bigger or smaller, from 50% to 300%, as a browser's zoom does: the layout gets less or more room and text, images and hit areas scale together. `AppOptions::zoom_keys` turns on Ctrl (Command on macOS) with `+`, `-` and `0`, through the steps of `ZOOM_STEPS`, and `zoom_step` gives the same steps to the application's own controls. `Ui::zoom` and `Context::zoom` read it. The zoom multiplies the screen's scale, and the accessibility tree and the input method's caret follow it. See "Windows" in [platform](docs/platform.md) and `examples/theming.rs`. A program that builds `AppOptions` without `..AppOptions::default()` needs the new field.
- Icons and check marks. `Icon` is a picture 16 pixels square, drawn in the text colour unless `Icon::tint` says otherwise. `MenuItem::icon`, `Command::icon`, `Tab::icon` and `TreeItem::icon` put one before the text, and `ListModel::icon` (none by default) does for a model of your own in `Ui::tree_view`. `MenuItem::checked` and `Command::checked` make a check item: a mark at its start when it is on, announced to assistive technology as a checked or unchecked menu item, and a check item in a native menu, which is built again after it is chosen so that its mark shows the application's state. A raster icon kept in its own colours also shows beside a command in a native menu. When any row of a menu has an icon or a mark, every row keeps room for one so that the labels line up. `Image` implements `Eq`, as its equality was already by identity. See the [widgets guide](docs/widgets.md) and `examples/panes.rs`. These are new fields of `MenuItem`, `Command`, `Tab` and `TreeItem`, which are built with `..Default::default()` since this release; a literal of one written out in full needs it.
- `AppOptions::window_state`: a file where the main window keeps its size, position and maximized state between runs, so that it opens where the user left it, as Qt's `saveGeometry` and the usual Electron window-state module do. A missing or damaged file, or a position on a screen that is gone, opens the window as before. Only the main window uses it, and on Wayland only the size and the maximized state are kept. See "Windows" in [platform](docs/platform.md) and `examples/application.rs`. A program that builds `AppOptions` without `..AppOptions::default()` needs the new field.
- `AppOptions::fonts` and `Font`: fonts the application ships with itself, such as a brand typeface or an icon font, loaded when the first window opens and named by a style like an installed family (`Style::font_family`, stylesheet `font-family: "Inter"`), so that text looks the same whatever the system has installed. `Font::from_static(include_bytes!(..))` does not copy the bytes. `TextSystem::add_font` is the same for a renderer or a harness of your own. Fonts came only from the system. See "Fonts the application ships" in [styling](docs/styling.md) and `examples/theming.rs`. A program that builds `AppOptions` without `..AppOptions::default()` needs the new field.
- `Command`, `MenuItem`, `Tab`, `TreeItem` and `Toast` implement `Default`, and are built with their constructors or with `..Default::default()`, like `Style` and the options structs. They were records written out in full, so the fields the next releases are expected to add (such as icons, and check marks on menu items) would each have broken every literal; now a 0.2.x release can add them. `TreeItem::new(id, label)` and `TreeItem::parent(id)` build a tree row without a literal, and `ItemId` implements `Default`. Nothing that compiles today stops compiling. See "What a release can add" in [API stability](docs/api-stability.md#what-a-release-can-add).
- `ListState::scroll_to(offset)`: a list, tree or grid scrolls to it when first declared and on the declaration after each call. `ListState::scroll_offset()` returns the offset last given to it (0.0 before), where it used to be always 0.0 because nothing could set it.
- Every public item of every published library crate except `glassmere-win32`, which builds only on Windows, is documented, and `#![warn(missing_docs)]` keeps it so: about 1,400 items had no documentation, from the `Style` properties and `Key` variants to the renderer's counters. The `Style` setters are generated by a macro that now requires a doc string, so a new one cannot be added without a doc.
- [MIGRATION.md](MIGRATION.md): every breaking change from 0.1.9, with the compiler's message and the fix. Its "after" code is compiled by the workspace.
- `Ui::gpu_view` and `GpuView`: a rectangle the application fills with its own wgpu drawing. It lays out like any leaf, paints a `Primitive::Custom` over itself whose rectangle follows its bounds as the layout has them, and sends pointer, wheel and (with `keyboard(true)`) key and text events to `on_event`, with positions in its own coordinates. With an `on_event` the view has the wheel to itself, and a press on it holds the pointer until the release, so a 3D viewport, a visualisation or a shader needs no widget of its own. `backdrop` and `underlay` paint under the hole, for the CPU renderer, which draws none. See "An application's own drawing" in [renderers](docs/renderers.md) and `examples/shader.rs`.
- `CustomWidget::hole`: an id for the application's own GPU drawing over the widget's whole box, painted as a `Primitive::Custom` with the widget's bounds when the scene is built. A `CustomWidget` written out with every field needs `..CustomWidget::default()`. `Ui::gpu_view` uses it.
- `RichGranularity` and `Granularity` are exported. They are fields of `RichOp::SetCursor` and `TextOp::Pointer`, which could not be built outside the crate without them.
- `CustomDraw::format`: the format of the target the callback draws into, which a pipeline has to match. `CustomDraw` is `#[non_exhaustive]`, so this adds a field without breaking a callback.
- Examples: `ide` (a mini IDE with a file tree, dock tabs, highlighting, find and replace and diagnostics), `dashboard` (a 12,000-row data grid, a live event list and KPI tiles), `shader` (a WGSL shader viewport) and `memo` (a long list skipped by `Ui::memo` while a counter beside it changes).
- A guide (`book/`, built with mdBook; its programs are built with the workspace and its tests run with it) and a `cargo generate` template (`templates/app`).
- Every published crate has a README of its own and complete crates.io metadata; `scripts/check-crate-metadata.py` checks it in CI.
- On Windows with the `platform` feature, the window's own menu bar shows the app menu. Windows with a custom title bar keep the drawn one.
  - `Ui::app_bar(AppBar::new().menu(menu))` is a title bar the view places itself, with the window's title, the menu, the window buttons and the resize edges, and it turns the system's title bar off. A `Ui::menu_bar` in the body is a second bar under it, and the native bar is used only when the view draws the menu neither way.
  - `Ui::menu_bar` draws flat headings with a hover and open highlight, and `MenuItem::separator()` is a rule in a dropdown.
  - Inside a title bar `Ui::menu_bar` is flat; in the body it is a strip across the window.
- Path styles, drawn the same way by the CPU and GPU renderers:
  - Stroke joins (`Join`: miter with `miter_limit`, round, bevel) and caps (`Cap`: butt, round, square).
  - Dashes with an offset (`Dash`). A pattern that would cut a path into more than `Dash::MAX_COUNT` dashes draws solid.
  - The even-odd fill rule (`FillRule`).
  - Linear and radial gradient fills (`Brush`), placed relative to the path's bounds.
  - See `examples/paths.rs`.
  - The embedded renderer draws a stroke's caps and joins, but not its dashes.
- `FocusRing`, with `Style::focus_ring` and `Style::no_focus_ring`: one widget's focus ring in its own width, colour and inset, or none. `Path::rounded_rect` in `glassmere-scene` builds the stroked outline the ring uses. See "The focus ring" in [styling](docs/styling.md).
- `Theme::contrast_issues`, with `ContrastIssue`, `MIN_TEXT_CONTRAST` and `MIN_NON_TEXT_CONTRAST`: the token pairs the built-in controls draw one on the other whose contrast is under the WCAG 2 AA minimum (text 4.5:1, the focus ring 3:1), for a test of a custom theme or stylesheet. The built-in themes have none. `Color::contrast_ratio` and `Color::relative_luminance` work it out for any two colours. The `theming` example shows the issues of the active theme.
- `NumberOptions::field_style`, `NumberOptions::stepper_style` and `NumberOptions::without_steppers`, and `Autocomplete::style`. The number input's field (44 tall with padding 10) and its 32 by 44 buttons, and the autocomplete's 280 by 44 field, were fixed; they can now be made compact to fit a bar or a pill, or the buttons left out (the arrow keys and the wheel still step the number). Nothing changes for code that sets none of them.
- `Style::z_index` (stylesheet `z-index`): where a node stands among overlapping siblings, as on a flex item in CSS. A higher value is painted later and hit first; siblings with the same value keep their declaration order, and layout and the focus order are unchanged. It orders siblings only, so for something above the whole window use a `popover` or `dialog`. A tree where no node sets it paints and hit-tests as before.
- `AppOptions::min_size` and `AppOptions::max_size`: the smallest and largest a window can be dragged to, in logical pixels, for a layout that does not fit in less. Unset (the default), the system decides. Windows the application opens inherit them, as they do the other options. A program that builds `AppOptions` without `..AppOptions::default()` needs the two new fields.
- `Style::offset_end(right, bottom)`: takes the node out of flow and pins its bottom-right corner that far from the parent's, as `position: absolute; right; bottom` does, so a badge or a floating button stays in the corner at any size. With `offset` as well, the node is pinned on both sides and stretches between them if it has no size. `offset` alone is unchanged.
- `VirtualListOptions::fill` (and `VirtualListOptions::filling()`): a list, tree or grid body that is as tall as the room its parent leaves instead of `height` tall, so the bars around it need no pixel heights. It declares rows for the whole window, so a resize leaves no gap, and scrolls to a row by the height it was laid out at; `height` is only what it assumes until the first layout. The parent needs a height of its own. Unset, nothing changes.
- `Style::text_align` (stylesheet `text-align`) with `TextAlign`: `Start`, `Center`, `End` or `Justify`. It sets where the lines of wrapped text sit between the edges of the box (the shaper aligns them, so selection and carets follow), and where a single line sits in a box wider than it, so a right-aligned table cell or a centred title needs no `justify_content`. It is inherited like the font, follows the reading direction (`End` is the left edge in a right-to-left window), and a `Justify` line that is alone, or the last of a block, is not stretched. `TextStyle` gains `align` (default `Start`), so a struct literal of `TextStyle` without `..TextStyle::default()` needs the new field. Unset, nothing changes.
- `Style::line_height` (stylesheet `line-height`, a multiple of the font size, `1.4` unless set) and `Style::letter_spacing` (stylesheet `letter-spacing`, pixels added after every character, negative tightens). Both are inherited like the font, so one value on a column sets every label in it, and a label's own value wins. The shaper takes them (selection and carets follow), `MonospaceMeasurer` and the embedded renderer lay them out too, and the rich editor's blocks inherit them. `TextStyle` gains `line_height` (default `1.4`) and `letter_spacing` (default `0.0`), so a struct literal of `TextStyle` without `..TextStyle::default()` needs the new fields. Text areas and code editors keep their own `1.4` line pitch. Unset, nothing changes.
- `Style::hidden` (stylesheet `visibility: hidden`): the node and everything inside it keep their place in the layout but are not drawn, hit, focused or reported to accessibility, so a toolbar button can disappear without the row reflowing (declaring nothing is still how to take space away, like `display: none`). Hiding what holds the focus drops it. Unlike CSS, a hidden subtree cannot show a child again. Adds a public field to `Style`, as before; unset, nothing changes.
- `Style::unclipped` (stylesheet `overflow: visible`, with `overflow: hidden` the default): what is inside a row, column, container or grid is no longer cut off at its box, in what is drawn and in what can be hit, so a badge can hang over the corner of a button. It still lies under the clip of the nearest ancestor that clips, and a scroll view, a list, a tab strip, a popup and a popover always clip. While any node in the window is unclipped the hit test cannot skip subtrees by their clips, which costs a search of the whole tree for a point. A group opacity on the unclipped node composites what hangs over it too, in an offscreen layer as big as the window; a transform moves it with the box (tested for a translation). Adds a public field to `Style`; unset, nothing changes.
- `Style::basis` (stylesheet `basis`) and `Style::flex(factor)` (stylesheet `flex: 1`): what `grow` and `shrink` start from, as `flex-basis` and the `flex` shorthand are in CSS. Without a basis, children with `grow` 1 share what is left after their own sizes and end up unequal; `flex(1.0)` is `grow` 1, `shrink` 1 and a basis of 0, so children share the whole space by their factors whatever is in them, which is what `flex: 1` does on the web. `Style::default()` has no basis (`Auto`) and lays out as before.
- `Style::blocks_pointer` (stylesheet `blocks-pointer: true`): a node that takes the pointer wherever it is, as a box does in a browser, so a click or hover on it does not reach what lies under it. A container is otherwise transparent to the pointer, and a card, panel or floating toolbar drawn over a button left the button clickable through it; with this set the panel shields it, and what is inside the panel still takes the pointer first. Off by default, so nothing changes for a style that does not set it.
- `Style::text_overflow` (stylesheet `text-overflow: ellipsis`) with `TextOverflow`: a single line of text in a label, a button or the like that is wider than its box ends with `…` where the next character would not fit, as in CSS, instead of being cut at the edge. It is cut between grapheme clusters, measured by the same text measurer the layout uses, redone only when the room, the text or the style changes, and what a screen reader and a selection see is still the whole text. `Clip` is the default, so nothing changes for a style that does not set it. Text that wraps is not affected.
- `Style::reverse` (stylesheet `reverse: true`): lays a row or a column out from its end, as `flex-direction: row-reverse` and `column-reverse` do. The first child is at the end of the main axis and the rest follow back from it; only the layout is reversed, not the focus order or the order the children are declared in. `Justify::Start` and `Justify::End` are now relative to the main axis, as `flex-start` and `flex-end` are, so in a reversed row `End` is the left edge; everywhere else they are what they were. `reverse` is off by default.
- `Style::text_decoration` (stylesheet `text-decoration: underline` and `line-through`) with `TextDecoration`: a rule under or through a single line of text, in its colour, for a label, a button and the like that do not wrap. Only links were underlined, and always. A link is still underlined whatever the style says, and `None` is the default, so nothing changes for a style that does not set it. Text that wraps has none.
- `Style::margin`, `Style::margin_edges` and the `Edges` type: room kept clear outside a box, per side. `Style::border` and `Style::border_color`: a border drawn along the edge of the box, inside it, that follows its radius and takes room like padding. `Style::inset` is the padding and the border together, which is where the content starts. In a stylesheet: `margin`, `margin-top`, `margin-right`, `margin-bottom`, `margin-left`, `border`, `border-width` and `border-color`. See "Margin and border" in [styling](docs/styling.md).
- `Style::wrap_items(true)`: a row or a column whose children go on to a new line when the next does not fit, as `flex-wrap: wrap` does. The gap is between the lines too. In a stylesheet: `wrap-items: true`. See "Wrapping rows" in [styling](docs/styling.md).
- `Ui::spacer(style)`: an empty box that only takes room, for a fixed gap or, with `grow(1.0)`, to push what follows in a row to the far end. It draws nothing, takes no input and is left out of the accessibility tree.
- `Style::align_content` (stylesheet `align-content`): how the lines of a wrapping container (`wrap_items`) share the room left across it. Unset, they are laid out as before.
- `Style::padding_sides(Edges)`, and in a stylesheet `padding` with up to four numbers and `padding-top`, `padding-right`, `padding-bottom` and `padding-left`: padding per side on `row`, `column`, `grid`, `container` and the other nodes that hold nodes. A control that draws its own content (label, button, field, scroll view, list) keeps the one `padding`. `Style::padding` and `padding: 8` are unchanged.
- `Style::border_sides(Edges)`, and in a stylesheet `border-top-width`, `border-right-width`, `border-bottom-width` and `border-left-width`: a border of its own width on each side of a node that holds other nodes, so one edge can carry a rule (a header's underline, the mark beside the current item). A side of 0 draws nothing. The sides are drawn straight, and a label, button, field, scroll view or list keeps the one `border`.
- Automatic margins: `Style::margin_left_auto`, `margin_right_auto`, `margin_top_auto`, `margin_bottom_auto`, `margin_x_auto`, `margin_y_auto` and `margin_auto_edges(AutoEdges)`, and in a stylesheet `margin: 0 auto` and `margin-left: auto`. An auto margin takes the room left over along its side, as `margin: auto` does in CSS: `margin-left: auto` pushes a child to the end of a row, and auto margins on both sides centre it across a column. A side that is auto ignores its number. Nothing changes for a style with none.
- `Style::cursor(Cursor)` sets the pointer over a node and what is inside it, and `Context::cursor(id)` is what a host shows. The winit host now takes its pointer from it. Without a style the pointer is as it was: a hand over a widget that takes a press, an I-beam over text, resize pointers over dividers. See "The pointer" in [styling](docs/styling.md).
- `Style::focusable(false)` takes a node out of the focus order and stops a click from focusing it, for a widget that is focusable by kind, such as a divider or a scroll container, and not wanted as a stop. The node still reacts to the pointer. See "What takes focus" in [styling](docs/styling.md).
- `Semantics::switch`: a checkbox that is announced as a switch. `Ui::switch` sets it, so the accessibility tree says `switch` where it said `checkbox` (assistive technology reads "on" and "off" for it, and the web does the same), and a switch of the application's own sets it with `Role::Checkbox`. `Role` is unchanged, so a program that looks a switch up by `Role::Checkbox` still finds it. A struct literal of `Semantics` without `..Semantics::default()` needs the new field.
- A widget of your own can be clicked: `WidgetBuilder::on_click(message)` sends it for a press and release on the same widget, and for Enter, Space and an assistive Activate, and `Ui::custom` does the same. Dragging off and letting go sends nothing. Before, only `Role::Button` was pressed, and a painted control had to track its own hover to tell a click from a drag.
- `Semantics::checked`, `selected` and `expanded` carry a widget's state to assistive technology, as for the built-in checkbox, tab and disclosure. `Semantics` is built with `..Semantics::default()` everywhere in the documentation, but a `Semantics { .. }` written out in full, as `examples/dial-widget` did, no longer compiles until it ends with `..Semantics::default()`. The same goes for `Style`, which gained `cursor`, `focusable` and `focus_ring` in this release.
- A recipe for a button with an icon beside its label, in "A button with an icon" in the [widgets guide](docs/widgets.md): a widget of your own with `Role::Button`, sized with `Ui::measure_text`, clicked with `WidgetBuilder::on_click`. `tests/icon_button.rs` checks it. No new API.
- `Theme::success`, `Theme::warning` and `Theme::danger`, with the stylesheet tokens `success`, `warning` and `danger`: the marks of success, warning and error toasts, which were fixed colours and followed neither a custom theme nor a stylesheet's `token` line. The light theme has darker values that read on white. A `Theme` literal without `..Theme::dark()` (or `light()`) needs the new fields.
- `Context::set_pressable_cursor` and `AppOptions::pressable_cursor`: the pointer over a button, a check box, a tab or a link, a hand (`Cursor::Pointer`) by default. `Cursor::Default` is the arrow a browser shows there, for an application that wants the web's behaviour in every window without a `Style::cursor` on every node (a style on the root would also take the I-beam from the text fields). A node's own `Style::cursor` still wins, and text fields, dividers and disabled widgets are as they were. A program that builds `AppOptions` without `..AppOptions::default()` needs the new field.
- `UiEvent::SetNumber(f64)`: what a widget of your own (`Ui::widget`) hears when assistive technology sets its number or steps it up or down. Such a widget with `Role::Slider` and a `numeric` value was announced to take `SetValue`, `Increment` and `Decrement` and took none of them. A step moves the declared number by `NumericValue::step` and every number stays in `min..=max`; a widget with no `numeric` gets only a set number. `examples/dial-widget` handles it. See [accessibility](docs/accessibility.md).
- `Ui::style_warning(message)`: reports a problem with a style that came from outside the program, such as a value in a markup file, through `Context::style_warnings`, which only unknown class names reached before. The list keeps each text once and at most 64.
- `Style::is_property(name)`: whether `Style::set_property` knows a property name, whatever the value.

### Changed

- The `label` of `VirtualListOptions`, `PropertyGridOptions`, `CodeEditorOptions` and `RichEditorOptions` is empty in their `Default`, which means the built-in (translated) name, so a program that read the default label sees an empty string. The rich editor's toolbar buttons are keyed by their message key (`$block-glassmere-rich-heading-1`), not by the English tooltip (`$block-Heading 1`).
- The self-contained built-in widgets move into a crate of their own, `glassmere-widgets`. They are now methods of the `UiWidgets` trait, which `glassmere` re-exports: add `use glassmere::UiWidgets;` (or import `glassmere::*`) where a view calls them. It holds `Ui::switch`, `Ui::radio`, `Ui::radio_with`, `Ui::progress`, `Ui::spinner` and `Ui::collapsible`, with `Switch`, `Radio`, `Progress`, `Spinner` and `Collapsible`; `glassmere::Switch` and the other paths through the facade are unchanged, and code that depends on `glassmere-core` alone adds `glassmere-widgets`. The crate builds without `std`, as the kernel does. `glassmere_core::kernel` is the hidden interface the widgets are built on; it is not a stable API. See [architecture](docs/architecture.md).
- A stylesheet's `shadow: x y blur ...` reads `blur` as CSS's `box-shadow` does, as the blur radius, which is twice the standard deviation `Shadow::blur` holds. A value copied from CSS now looks as it does in a browser; one written for 0.1.9 draws twice as sharp, so double it to keep the old look.
- A slider's and a range slider's caption shows as many decimals as the step has: "Volume: 50" for a step of 1 and "Opacity: 0.35" for 0.05, where it always showed two ("Volume: 50.00"). The accessible value is unchanged.
- The self-contained built-in widgets move into a crate of their own, `glassmere-widgets`. They are now methods of the `UiWidgets` trait, which `glassmere` re-exports: add `use glassmere::UiWidgets;` (or import `glassmere::*`) where a view calls them. This release moves `Ui::switch`, `Ui::radio`, `Ui::radio_with`, `Ui::progress`, `Ui::spinner`, `Ui::collapsible`, `Ui::checkbox`, `Ui::checkbox_with`, `Ui::slider`, `Ui::range_slider`, `Ui::color_picker`, `Ui::color_button`, `Ui::calendar`, `Ui::date_picker`, `Ui::date_input` and `Ui::time_input`, with `Switch`, `Radio`, `Progress`, `Spinner`, `Collapsible`, `Checkbox`, `RangeSlider`, `ColorPicker`, `DEFAULT_SWATCHES`, `Calendar`, `DatePicker` and `TimeInput`. Lists, the data grid, the text editors, tabs, split panes, the dock and the property grid, which run on engines of the core, stay methods of `Ui` itself; `glassmere::Switch` and the other paths through the facade are unchanged, and code that depends on `glassmere-core` alone adds `glassmere-widgets`. The crate builds without `std`, as the kernel does. `glassmere_core::kernel` is the hidden interface the widgets are built on; it is not a stable API. See [architecture](docs/architecture.md).
- `Cargo.lock` takes `zbus_xml` 5.2.1, which drops the `quick-xml` 0.38 that two advisories (a quadratic-time attribute check, and unbounded namespace allocation) name. It reached the build through Linux accessibility. CI now runs `cargo deny` against `deny.toml` for advisories, licenses, duplicate-source and registry rules.
- A newer `Effects::spawn` job under a key supersedes the older job under that key whatever types of value they send. Before, only jobs that sent the same type were superseded, although `cancel(key)` reached both. The docs of `spawn`, `cancel`, `running` and `channel` say that a result arrives in the next batch beside whatever else is waiting, not in a batch of its own.
- `TextDocument` counts only `\n` as a line break (`\r\n` and `\r` are made `\n` when text enters it). U+000B, U+000C, U+0085, U+2028 and U+2029 stay inside their line in `line`, `len_lines`, `line_range`, `position`, `offset`, `word_at` and the cursor motions; before, `len_lines` counted them while the rest did not, so End on such a line could land on the next one. The `ropey` dependency is built without its `unicode_lines` and `cr_lines` features to make the rope agree.
- `Ui::data_grid` rejects a `VirtualListOptions::height` that is not finite and positive, as `virtual_list` and `tree_view` do: a debug build panics and a release build reports a misuse. A grid with a height of 0, a negative one or NaN used to be given 1. Use `.filling()` to take the room the parent leaves.
- Window placement. A window opened with a `modal_owner` is centred on its owner's screen (`Placement::WithOwner` could never apply before). `Placement::Centered`, and `WithOwner` without an owner, use the screen of the pointer when it was last inside one of the application's windows, otherwise the primary screen; it was always the primary screen. winit has no cursor-position query, so this is the best that can be known.
- Docking. A tab dropped on a strip lands after the tab it follows even when the group holds a panel the application does not declare (the position counted only declared tabs). In a right-to-left layout the drop indicators, the previews and the panel menu's "Dock left" and "Dock right" dock on the side they show; `DockZone` and `DockLayout::move_panel` stay logical (first and second side). `DockLayout::apply` returns false for a `Raise` of the frontmost float and for a `FloatRect` it already has; a caller that saved or redrew on every result of those two should expect false when nothing changed.
- A `Transition` with a duration of zero and a delay holds the old value until the delay has passed, as one with a duration does. It used to show the new value at once.
- `NumberOptions` with a step below 1e-9 shows nine decimals, the most it shows, instead of none.
- `MonospaceMeasurer` moves a right-to-left block only when it wraps, as `TextSystem` does. A test that relied on the shift of an unwrapped block needs `TextWrap::Word`.
- `TextGeometry::caret` at the offset before a line break is the end of its line, not the last stop of the block, and `TextGeometry::hit` on an empty line gives the start of that line. `TextSystem` no longer gives a text that ends in a line break two caret stops at its end offset.
- The CPU renderer draws an inset `Shadow` with its `spread` and `offset` as the GPU and embedded renderers do. A spread that shrinks the shape away darkens all of the rectangle (inset) or draws nothing (outer) in all three; the embedded renderer drew nothing for an inset one.
- `glassmere-markup`: `key` names an element by its value, so focus and typed text follow a loop item through a reorder. `checkbox`, `radio`, `slider`, `spinner`, `tabs` and `tab` honour their class and style properties (a slider, tabs and a tab with a style are wrapped in a container; without one nothing is added). Each `Markup::show` call has its own key prefix, so two views under one parent do not collide. The node keys of markup elements changed for these (`gm0` is now `{file}:{line}:{col}/gm0`, and a keyed element is `{name}~gm{id}`): widget state kept under the old keys is lost once, and a test that finds markup nodes by key needs the new ones.
- `glassmere-designer`: `edit::set_text` and `Msg::Text` take the text as written in the file between the quotes, escapes included, as the Text field shows it. They used to take the literal text and escape it, so what the field showed was escaped a second time. A text that would not read back as typed is refused. Pass `Text::raw`, or escape `\`, `"` and newline yourself.
- The inspector's Events list follows the newest event of a recorder that is full; it only did while the count was still growing.
- The `bench` example times what its phases are named for: the `open` phases time the opening frame (new for the table and the tree), `tree/expanded` is `tree/still`, and a `still` phase asserts that it declares nothing.
- `glassmere-win32` documents every public item, builds with `#![warn(missing_docs)]`, and describes itself as the one library crate with unsafe code.
- The default features are `desktop`, `derive` and `images`. `syntax`, `fluent` and `regex` are no longer on by default, because only some applications use them: one with no code editor compiled a syntax highlighter and its grammars. An application that uses `glassmere::syntax`, `glassmere::fluent` or regular expressions in the code editor's find bar names them, as in `glassmere = { version = "0.2", features = ["syntax", "fluent", "regex"] }`. Without `syntax` or `fluent` the module is not there, and the compiler's error names the feature; without `regex` the application compiles, and a search that asks for a regular expression finds nothing and says in `FindState::error` that the feature is off. With the defaults the crate now depends on 297 crates on Linux, 209 on Windows and 200 on macOS, where it depended on 332, 248 and 238. What that saves is building them, about a tenth of the processor time of a clean build. A release binary is the size it was, because the linker already left out what the application did not call ([footprint](docs/performance.md#footprint)). A later release can put a feature back among the defaults without breaking anyone, and cannot take one out. See section 9 of [MIGRATION.md](MIGRATION.md).
- `AppOptions::devtools` is on by default in a debug build only. It was on in every build, so a released application opened the inspector on F12 or with `GLASSMERE_INSPECT` set, and kept its last 256 input events for the Events tab, typed text among them. A release build now does neither unless the application sets `devtools: true`, which is how to read the frame times of one; `false` still leaves the inspector out of a debug build. A debug build is one with debug assertions, which Cargo's `dev` profile has. The examples `ide`, `reactive` and `application` turn the inspector on, and the `cargo generate` template leaves it to the default.
- The minimum supported Rust version is 1.92, up from 1.90, because muda 0.22, rfd 0.18 and tray-icon 0.27 need it. taffy is 0.16.
- `Style::transition`, `layout_transition`, `enter`, `exit`, `animation` and `background_image` are `Option<Box<_>>`, as `gradient` and `shadow` are, so a node that sets none of them carries a pointer for each: `Style` is 552 bytes, down from 768 in 0.1.9, and building, moving and comparing one for every node of a frame is faster. The setters (`Style::transition(..)` and the like) and the stylesheet are unchanged; code that assigns the fields wraps the value in `Box::new`.
- `Style::default()` keeps its 12 px `gap` and its `shrink` of 0. The notes of 0.1.9 said that changing them waited for this release. They stay as they are: every row and column of every application is laid out with them, and other values would move them all without a compile error. `Style::web()` has the flex defaults of CSS (`gap` 0, `shrink` 1 and stretching `align_items`) for a container that should behave as one does there; see [Coming from the web](docs/from-the-web.md).
- `Stroke` is no longer `Copy`, because its dash pattern is a `Vec`. `Primitive::Path`'s `fill` is an `Option<Fill>`, which holds a brush and a fill rule; `Some(color.into())` gives a solid fill.
- A gradient whose start and end are the same point paints its last stop on the GPU as well as on the CPU. The GPU used to paint the first stop.
- wgpu 30. It is part of the public API through `AppOptions::gpu`, `CustomDraw` and the renderer, so an application that draws with wgpu itself needs wgpu 30 too.
- Most public enums are `#[non_exhaustive]`, so a later release can add a variant without breaking a `match`; a `match` on one needs a `_` arm. The closed sets that stay exhaustive are listed in [API stability](docs/api-stability.md#what-a-release-can-add).
- Structs the framework fills in and the application only reads are `#[non_exhaustive]` and cannot be built outside their crate. Among them are `FrameStats`, `MemoryReport`, `NodeSnapshot`, `NodeDetails`, `CollectionInfo`, `FrameDiagnostic`, `GraphNode`, `DragInfo`, `GestureResponse`, `RichEditorResponse`, `ResolvedText`, `Swipe`, `Pen`, `WidgetInput`, `RenderStats`, `CpuStats`, `CustomDraw`, the GPU profile and memory types, the devtools records, and the error types `DockLayoutError`, `StyleSheetError` and `FluentError`.
- Options structs are built with `..Default::default()`, so they can gain fields without breaking an application. `Stroke` and `DialogOptions` now implement `Default`.
- A widget that takes no typed text shows its focus ring after the keyboard and not after a click or a touch, as a browser does. A field you type into still always shows it, and so does a window before the first press. A press hides the ring and the next key that does something shows it again. Code that checked for the ring in a scene after a click, as a snapshot test might, sees none: focus the widget with `Tab` or `Action::Focus` first.
- Over a scroll area the winit host showed a hand, because a scroll container was focusable by kind; it shows the arrow. A button with `Style::focusable(false)` keeps its hand.
- A scroll container is focusable only while it scrolls. One that fits its content, as a pane that is only there for layout, no longer takes focus from a click on it or on empty space or a spacer inside it, and Tab no longer stops on it. A click there leaves focus where it was, or clears it, as a click on a plain container does. A container that overflows still takes focus, so that the arrow keys, Page Up and Page Down scroll the one you clicked. It was focusable whatever it held; code that focused an empty scroll view with `Action::Focus` now finds the action refused.
- A widget of your own with the role `Checkbox`, `Radio`, `Tab`, `MenuButton`, `MenuItem` or `Option` is pressed like one with `Button`: a click, Enter and Space activate it. It was announced as what it said but reached by neither. A widget with one of these roles that handles Enter and Space itself through `on_event` now hears `UiEvent::Key` and then `UiEvent::Activate` for each press, where it heard only the key; one that toggles on both toggles twice, so handle one of them, or move to `on_click`, which is sent once. Its `PointerDown` and `PointerUp` are unchanged.
- A frame that declares nothing no longer builds a text style for each text field: a field is prepared against the style it was last shaped with until the next declaration, which is the only time a node's style changes. An idle frame of 300 fields is about 15% faster than in 0.1.8.
- The light theme's `accent`, `focus` and `thumb` are darker (`#0f766e`, was `#0d9488`), so they can be told from what they lie on.
- CI runs the kernel's tests in a release build, the GPU tests on a software Vulkan adapter (not required yet) and `cargo publish --workspace --dry-run`, which caught the dev-dependency of `glassmere-core` that closed a cycle with `glassmere-widgets` and is gone from its published manifest. [docs/releasing.md](docs/releasing.md) describes how a release is made.
- The clippy lint table is stricter: `must_use` on pure results, no `let _ =` on a `#[must_use]` value, no printing from library code, `# Errors` and `# Panics` sections, a reason on every `#[allow]`, and a 100-line limit per function (`clippy.toml`). Behaviour is unchanged; `#[must_use]` is added to many public functions, which `crates/glassmere/tests/api.rs` records. [CONTRIBUTING.md](CONTRIBUTING.md#lints) lists the rest.

### Removed

- `GridState::cursor` and `GridState::scroll_x`. Nothing read or wrote them: the grid keeps its current cell and its sideways scroll in its node. Delete any assignment to them.
- `RichEditorResponse::changed` and `RichEditorResponse::selection_changed`. `Ui::rich_editor` never set them, so they were always false. The application applies each `RichOp` itself in `update`, so it already knows what changed; `link_at_cursor` stays.
- `TextDocument::rope`. Use `TextDocument`'s own text methods.
- `Harness::state_mut`. Use `Harness::app_mut`.
- `Path::dashed`, `Path::with_cap`, `Path::with_join`, `Path::cap`, `Path::join`, `LineCap` and `LineJoin`, added in 0.1.9. A stroke says how it ends, turns and dashes: `Stroke::cap`, `Stroke::join` and `Stroke::dash`, drawn the same way by every renderer.
- `glassmere_win32::CaptionEvent` and `Caption::take`. Use `Caption::take_input`, which reports the same events as `CaptionInput`, and the presses besides.
- `hot::active`. Nothing called it. The development runner sets the variable named by `hot::STATE_ENV`.
- With the `diagnostics` feature, `GLASSMERE_MEMORY_PROFILE`, `GLASSMERE_FRAME_LATENCY` and `GLASSMERE_BINDING_LIMIT`. Set `GraphicsOptions::memory_policy`, `maximum_frame_latency` and `max_resource_bindings` instead. `GLASSMERE_MEMORY_TRACE` stays.
- For contributors: `--flamegraph` and `--folded` of the `profile` runner. Record it with `samply`, as [measuring and profiling](docs/profiling.md) says.

### Fixed

- A window or screen larger than the device's largest texture (several screens or a high scale factor can reach 8,192 pixels along a side) made wgpu panic when the surface was configured. The device is asked for the adapter's largest texture, up to 16,384 pixels, and the desktop host sizes the surface to the window up to `max_texture_dimension_2d` and renders at that size.
- A lost graphics device (a driver reset, a removed GPU, a changed remote session) left a dead window or a panic, and a lost surface was recreated again and again. Every window is woken when a device is lost, so that an idle one does not stay dead. The window now makes a new device and surface once, and is painted by the CPU renderer, as at start, when that fails or they are lost before a frame is shown. wgpu errors that cannot be returned are reported and no longer panic. `GpuSetup` runs again on the new renderer. See "Plugging one in" in [renderers](docs/renderers.md).
- The light theme's `track` was 1.4:1 against the window, so an off switch, the groove of a slider or progress bar, a field's border and a divider were hard to see. It is `#808fa5` now, 3.1:1. `Theme::contrast_issues` also checks the `track` and the `thumb` on the window and surfaces (3:1), which it did not look at. The accent fill on the groove is about 1.7:1 in the light theme as a result, as both cannot be 3:1. A disabled slider, range slider or progress bar has the control's colour for its groove, so that its value is still the darker part.
- The data grid paints a refused edit in the theme's `danger` with the window's colour for the text, where it was a dark red literal under the theme's text, 1.8:1 in the light theme. A single-line editor's caret is in the colour of its text, where it was always the theme's `text`. Text selected in the refused cell is below 4.5:1.
- Image decoding is bounded. A 68-byte PNG that declared 2^20 by 2^20 pixels aborted the process, and one whose header made the pixel count overflow panicked. A file is now at most 256 MiB, a raster image at most 16384 pixels along a side and 256 MiB decoded, an SVG file at most 16 MiB (a vector image rasterizes within the same side and byte limits), and a file over a limit is an `Err`. A decoder that panics on a damaged file, such as `usvg` on an SVG filter with a huge `order`, is an `Err` for that file as well, where it ended the loader thread and left every later image loading forever. See [limitations](docs/limitations.md).
- Drop-down lists, menus, popovers, tooltips and dialogs cast a shadow and have a 1 px edge in `popup_border`, and drop-down lists and menus are rounded, with rounded highlights. They were flat, so a white menu or tooltip in the light theme had no visible edge, and a popover over a dialog blended into it. A style's own shadow or border replaces them.
- Changing a node that casts a shadow repaints as far as the shadow reaches. Only its box was repainted, so a shadow that changed or moved could leave a stale edge behind.
- What a scroll area with a border scrolls is cut inside the border, as CSS cuts overflow at the padding box. It was cut at the outside of the box, so rows slid over the border at the top and bottom.
- Scrollbars keep 2 pixels from the border and from the ends of their track, the horizontal one stops short of the corner the vertical one runs into, and a thumb is at least 24 pixels long, where it was 12. Thumbs sat on the border and over the rounded corner, and the horizontal thumb could run under the vertical bar.
- A slider's thumb answers the pointer: it grows a halo in the accent while the pointer is over it and a stronger one while it is dragged, as Chromium, Qt and GTK sliders do. It looked the same at rest, under the pointer and while dragged.
- A disabled slider or range slider fills its track in the disabled text colour. The filled part kept the accent, so only the thumb looked disabled.
- In the light theme a switch that is off has a knob in the window's colour. Its knob was in the accent, which made it look on.
- The accessibility tree no longer holds an empty label for every row of a tree (its indent), above and below the rows of a list, tree or grid in view, beside a dock tab strip, a grid's frozen columns, the rich text toolbar and a property grid's titles. They were spacers made of labels with no text, which a screen reader could stop on; they are now `Ui::spacer`s.
- Every published crate's package carries the Apache-2.0 license text. 0.1.9's carried none, because a package holds only its own folder. `scripts/check-crate-metadata.py` fails when a crate's `LICENSE` is missing or differs from the repository's.
- The links in each crate's page on crates.io no longer lead to a 404. 0.1.9 shipped README links such as `docs/architecture.md`, which crates.io resolves against the crate's own folder, `crates/glassmere/docs/`, where nothing is. Every README link is now a full address, `scripts/check-crate-metadata.py` fails on a relative one or on a link to a path the repository does not hold, and a documentation link from one crate's page to another's by relative path, which docs.rs cannot follow, is an address too.
- Examples: the workbench's custom action answers mouse clicks; `dialogs`, `application` and `windows` can reopen a window closed from its title bar, and `windows` opens its second window from a button; a clipped star in `paths`, the cramped Size field in `properties`, toast numbering in `animations`, the `bindings` window title and an error glyph drawn as emoji in `ide` and `dashboard` are fixed.
- On Windows notifications were labelled "Windows PowerShell". With `AppOptions::app_id` set they are posted under it, and the first one registers it for the current user (`HKCU\Software\Classes\AppUserModelId`) with the window's title as the name, unless a name is there already. `glassmere-win32` gains `register_app_id`.
- `glassmere_testing::assert_snapshot` never returned when the snapshot and the text differed only in how their lines end (a missing final newline, or a `\r` in the text). It fails and says so.
- `Align::Baseline` in a column moved the children over one another. It lines up the text of a row only, and does nothing in a column.
- A view covered by `App::view_state` no longer runs on every real click, Enter or Space: pressing a button, checkbox, switch or radio button that has a handler no longer counts as a change on its own.
- `Action::SetText` on selectable text, which is read only, returned true without changing anything. It is refused.
- The inspector's Frames tab reads `Export failed: ...` when the CSV export fails, where it read `Written to failed: ...`.
- The designer's `Msg::Palette` and `Msg::Size` with an index past the end panicked. They choose the last entry.
- A lone `/` in the text form of a dock layout is reported as an error naming its line. `DockLayout::parse` used to take it as a comment and drop the rest of the line without a word, although only `//` starts one.
- A button with its own opaque background shades it on hover and press instead of switching to the theme's fills, so its text stays readable.
- A switch that is on draws its knob in the theme's `window` colour; in the light theme the knob was invisible.
- A date picker with no value no longer draws its calendar muted.
- The focus ring is drawn over a widget's content and children, so custom widgets and list, tree and grid rows no longer hide it; custom widgets also get a 1 px `window` line inside it (use `Style::no_focus_ring()` if the widget draws its own indicator).
- The inspector's GPU memory list counts the damage canvas, so its total no longer sits below its own peak. The glyph atlas is still not counted, because glyphon does not report its size.
- A mouse click on a modal dialog's scrim dismisses the dialog again.
- Ctrl+F or Ctrl+H with the find bar already open focuses the query field and selects its text.
- Autocomplete suggestions highlight what is typed now.
- A double click in a text field selects the word and a triple click all of the text; a password field selects all on either. Tests with a stopped clock that press one spot twice need `Context::set_now` between the presses.
- With a menu of a menu bar open, hovering another heading switches to it, and Left and Right move to the neighbouring menu.
- Menus show every item the window has room for instead of scrolling after eight.
- On Windows a dropped file lands where it was released; `glassmere-win32` gains `cursor_position`.
- The inspector's Events tab lists keyboard events, without what is typed into password fields.
- `docs/platform.md`, `docs/architecture.md` and `docs/styling.md` now say what the code does: an explicit graphics backend that cannot start falls back to the CPU renderer, a list is updated from `GridMsg` by the application (only a grid has `GridState::apply`), and `wrap` does not inherit.
- `VirtualListOptions::fill` now works for `Ui::data_grid`. The grid's own column took only its width from the options, so a filling grid was as tall as its header and the rows had no room. It is now as tall as the room its parent leaves, with the header and footer inside it, as a list or tree is.
- The focus ring of a node with rounded corners and no opaque background was four square bars. It is now a stroked rounded outline for every node with a radius, drawn inside its box over its fill. A node with a gradient or a translucent background no longer loses it while focused: the old ring replaced the fill of an opaque node with the focus colour and drew the background back inside it, and skipped the gradient.
- Escape in a text field that is not composing reaches the dialog, popover or command palette around it. The field used to swallow it.
- Ctrl+C and Ctrl+A (Cmd on macOS) copy and select on selectable labels and read-only editors. The winit host sent them only to editable ones.
- Typing on a data grid starts editing the cell in a window, not only under `glassmere-testing`. Characters typed while the focus is on a widget that takes no text now reach the event areas around it as `UiEvent::Text`.
- A right click on a list, tree or grid row selects it before the context menu opens.
- A click on a list, field or editor that was only partly visible scrolled the page under the pointer, and the click was lost. A press no longer scrolls, on those or on a button or anything else.
- Undo in a single-line field takes back a whole run of typed characters, not one letter at a time.
- A style sheet color with non-ASCII text, such as `#aéaaa`, is reported as an error instead of panicking.
- Data grids, filling lists and code editors fill a resized or maximized window without waiting for input.
- A list or grid scrolled to the top stays there when its model is reordered or gains items at the front.
- Switching the theme repaints the whole window, including the area around the content.
- A reloaded style sheet's new token colours show at once on checkboxes, sliders and other controls.
- Sliders and range sliders are no wider than their container, so the thumb and focus ring are not cut off.
- Selections are painted as continuous rectangles, without seams at fractional scale factors.
- Rich text Markdown export keeps spaces outside emphasis markers and escapes text that would start a block.
- A wheel turned over an open menu or list no longer moves a tab strip, or anything scrolled sideways, underneath it. In a short window the menu did not scroll until the strip behind it had reached its end.
- The GPU renderer draws square rectangles with hard edges, so the rows of a selection in a text area no longer show a line between them.
- Touch. A finger drives a custom widget that hears the pointer (unless its role is pressed like a button's) and an event area that captures and consumes it, and other event areas hear a tap; before, neither got anything from a finger. A finger drags a scrollbar thumb. Two fingers drive two such widgets inside one scroll view. A finger that pans leaves the keyboard, the caret, the page and text being composed alone. A tap, or a pan over plain scroll areas, no longer runs a view covered by `App::view_state`, a fling of a virtual list declares the rows it reaches, a pan goes on after the finger leaves what it started on, and a data grid no longer jumps when panned.
- A mouse drag on a custom widget that takes no focus lost the moves and the release once outside it, and all of them inside a scroll view.
- A wheel turned over a popover, a dialog and its scrim, a floating dock panel or a toast no longer scrolls what lies underneath.
- Nor does the pointer there reach what lies underneath. A custom widget or event area under a popover heard the moves and the press and never the release, a drag source under it could be picked up, a drop target took a drop, a context menu opened, a press could page the scrollbar behind it, and a gesture area inside a popover lost its contact to one underneath.
- A `Ui::text_area`, or a code or rich editor given no height, with nothing to grow into was laid out zero high and could not be seen or pressed. It is now at least two lines high.
- A text area, code editor or rich editor dropped its input-method composition neither when it lost the keyboard nor when it became read-only, and went on drawing the uncommitted text.
- Rich text Markdown reads back what it writes: backticks in code spans and code blocks, parentheses and backslashes in link targets, bold next to italic, and underscores at the edge of a word, which are now escaped.
- The software and embedded renderers no longer leave seams between rectangles that meet at a fractional position.
- Task keys belong to the `Effects` they are used on. Two components, or a component and its parent, that spawned under one key such as "load" cancelled each other's jobs, and `Effects::cancel` and `Effects::running` in one component reached another's. `Effects::map` now gives a component keys of its own; see [MIGRATION.md](MIGRATION.md).
- A job started with `Effects::spawn` or `Tasks::spawn` runs on a thread named `glassmere-task` (with the key, for `Effects::spawn`). A panic in it is logged as an error on the `glassmere::diagnostics` target, and a thread the OS cannot make is logged instead of panicking the caller.
- `TaskSender::send` and `send_blocking` hand the value back as an error once the job was cancelled or superseded, instead of queueing it, so a stale job no longer takes room in the mailbox from the one that replaced it.
- `RichDocument::from_markdown` takes time in proportion to the text. Many openers with no closer in a line (`[`, `<u>`, `[x](`, backticks) made it quadratic; a closer that is not there is now looked for once per line.
- Shaping text for `TextSystem::geometry` and `geometry_rich` takes time in proportion to the glyphs of a run. One very long line took 16 times as long for four times the text, and each line of a wrapped paragraph walked the whole paragraph.
- `RichDocument::insert_text("")` with nothing selected is no longer an edit: it left an undo step, dropped the redo steps and advanced `revision()`, so an empty paste or input-method commit lost the user's redo history.
- A progress bar with little progress no longer draws past the end of its track.
- Muted text has more contrast in both themes, and a hint or date under the pointer stays readable.
- The designer saves through a temporary file renamed over the file, so that a watcher or another editor never reads it empty. A failed write stays on screen until a write succeeds, where selecting another element hid it, and `Msg::Move` leaves the selection alone when the file would not parse. After the file is changed elsewhere the selection is kept only where the element with its number is the same kind, class and text; elements are renumbered by any change, so `Msg::Delete` and `Msg::Move` could act on another one.
- The loop of `examples/embedded-firmware` reads the touch controller once per turn, as `docs/embedded.md` does. It read it twice, so a finger that lifted or landed between the reads lost the release or the press and left the button stuck. The thermostat writes `-0.5 °C` where it wrote `0.-5 °C`, and `Board::sleep` says that an interrupt that fired since the last poll must make it return at once.
- Examples: the Theme box of `controls` changes the theme, and the focus ring of its custom toggle goes round the pill without the knob covering it; `theming.style` colours the slider thumb with its accent and its light theme is readable; the panel of `embedded` keeps the pointer.
- A press outside an open popover closes it also when it lands on a text field, slider, split divider, dock handle, list row, scroll bar, text area or rich editor. Only a press that no widget took for itself closed it.
- A rich editor lays its blocks out again when its inherited font family, line height, letter spacing or text alignment changes, for instance with a theme switch. It kept the old layouts, so the caret, selection and hit testing disagreed with the text that was drawn.
- A password field with a reveal button (`TextInput::password_with_reveal`) takes the place the plain field would have had: its margin, `align_self`, minimum and maximum size, aspect ratio, basis, offset, `z_index`, opacity, transform and `hidden` apply to the row around the field and its button, where they applied to the field alone. A hidden field left its button on screen, and a field with a maximum width was narrower than its row.
- Text runs of an editor in the accessibility tree keep ids of their own for any editor, paragraph and wrapped line. The ids clamped the editor's node number to 24 bits, the paragraph to 22, the wrapped line to 9 and the piece of a long line to 8. Two editors with node numbers over 16,777,215 shared run ids, which AccessKit's consumer rejects with a panic; a paragraph past 4,194,303, a line wrapped past 511 times or a line over 65,000 characters made the runs of one editor repeat an id, so all but the first were left out of the tree. They are a hash of the four now.
- Backspace in an editor with auto-close and carets one character apart inside three quotes or backticks panicked, or deleted the text beside them. The pairs the carets share are now removed once.
- A toast whose duration is too long to add to the clock, such as `Duration::MAX`, stays until it is dismissed. It panicked when it was first shown.
- A window no longer panics when a toast lasts so long that its end cannot be a point in time, such as `Duration::from_secs(u64::MAX)`.
- A busy indicator that asks `PaintCx::busy_phase` for a loop of zero length gets 0, where it divided by zero.
- The software renderer no longer panics on an image whose source rectangle holds a NaN, or on a shadow whose rectangle, offset, spread or radius does. It draws nothing for them.
- Markup nested more than 64 levels deep (elements, parentheses, brackets, signs, a run of operators, a text inside the `{}` of another text, `else if`) is a `MarkupError` that names the limit. A few hundred levels overflowed the stack and aborted the process, and so did a few thousand operators in a row.
- A markup component that uses itself twice no longer hangs the view: a show stops after 100,000 elements, conditions and loops, and says so in `Context::style_warnings`. It expanded 2^32 times before its depth ran out. A component left out because it is used more than 32 levels deep is reported there too, where it was dropped without a word.
- A markup style property with a `{}` value is checked like a fixed one: an unknown name is an error when the file is read, and a value the style refuses is reported in `Context::style_warnings` when the view is shown. Both were ignored without a word.
- A markup `slider` whose `min` is not a number, such as `0 / 0` or the text `nan`, no longer panics in a `clamp`; the slider's own check of its bounds handles it, as for a slider in Rust: a debug build stops with the slider's message and a release build leaves the slider out.
- `StyleSheet::parse` skips a UTF-8 byte order mark at the start of the text, as the markup parser does; a sheet saved by Notepad failed on its first line.
- `StyleSheet::parse` returns an error for rules and `var()` fallbacks nested more than 16 levels deep, which overflowed the stack, for a value of more than 65,536 bytes once `var()` is replaced, which a few short lines could grow to gigabytes, and for variables that hold more than 1 MiB together, which a line copying a large variable grew by 64 KiB each.
- `DockLayout::parse` returns an error for splits nested more than 64 levels deep; a few thousand levels overflowed the stack.
- A label whose `text_overflow` changes from `Ellipsis` to `Clip`, or that starts to wrap, draws its whole text again; it kept drawing the cut it had.
- A data grid editor closes when the draft parses to the value the cell already holds (`30.0` over `30`, a number clamped to the maximum it is at); it stayed open and ignored Enter and Tab until Escape. Typing text while the cursor is on a bool cell no longer toggles it.
- After a frame was skipped or has to be retried (occluded, outdated or lost surface, a timeout), the next frame redraws the whole window; it redrew only its own damage and left what the skipped frame changed stale.
- The inspector's details panel lists the rest of the node's style that differs from the default (margin, border, opacity, z-index, hidden, offset, transform, cursor and the like); it showed 29 of the 70 fields, and none of those that tell why a box is where it is.
- The `bench` example, which makes the table of `docs/performance.md`, moved from `glassmere-core` to `glassmere-bench` (`cargo run -p glassmere-bench --example bench --release`) and runs on the benchmark crate's table, outline, source and wall apps, which it had written a second time; its phases and counters are the same. It warns on a debug build.
- `LiveMarkup` says so over the view when its file is not UTF-8 text (a UTF-16 save from Notepad or PowerShell), and keeps the last good version; it showed nothing new and no message.

## [0.1.9] - 2026-11-29

### Added

- A view that is not run. `App::view_state` is an opt-in promise that the view reads nothing from the application but the value it returns and the sources of its bound labels. A message after which it is equal to what it was when the view last ran no longer runs the view; the default, `None`, runs it after every message as before. `Ui::bound_label` shows a `Signal<String>` or a `Memo<String>` (anything that implements the new `TextSource`) and follows it: when the source changes, the label's text is replaced in the retained tree, measured again if its size changed, repainted and published to the screen reader without the view running. See `examples/bound.rs` and "Declaring nothing" in [state](docs/state.md).
- `Ui::measure_text`, `Ui::measure_text_wrapped` and `Ui::text_style`: how big some text is, asked of the same measurer the layout uses, from inside a view. A control you paint yourself can size itself to its label without a table of glyph widths. See "Sizing it to text" in [widgets](docs/widgets.md) and `examples/layout.rs`.
- `Path::arc_to` and `Path::from_svg_data`. `arc_to` draws an elliptical arc as SVG's `A` command does (radii, rotation, the large and sweep flags), stored as cubic curves; `from_svg_data` reads the `d` attribute of an SVG path, with `M L H V C S Q T A Z` in absolute and relative forms, so an icon needs no image feature and no parser of your own. `Path::current_point` is where the next segment starts, and `SvgPathError` says at which byte the data is wrong. They need no new dependency and work without `std`.
- `Ui::checkbox_with` and `Ui::radio_with`, with the builders `Checkbox` and `Radio`, and `Ui::tabs_styled` with `TabStyle`: a check box, a radio button and a tab strip with a style of your own. They were a button's 12 px of padding on every side (a box with a short label is 46 px tall), and the tabs a fixed look; a style with less padding fits a toolbar or a table row. `ui.checkbox`, `ui.radio` and `ui.tabs` are what they were. `Switch`, `Collapsible`, `Link` and `Button` already took a style.
- `Path::dashed(dashes, phase)`: the path cut into dashes, as a stroke with SVG's `stroke-dasharray` would draw it, for a dashed line, a dashed outline or a marching border. It returns a path of open subpaths to stroke, so it works with any renderer and changes nothing in `Stroke`. Caps and joins other than the stroke's own mitre and square ends are not part of it.
- Caps and joins for a stroked path: `Path::with_cap` (`LineCap::Butt`, `Round`, `Square`) and `Path::with_join` (`LineJoin::Miter`, `Round`, `Bevel`), read back with `Path::cap` and `Path::join`. They are properties of the path, so `Stroke`, which is still a width and a colour, and every place that builds one are untouched, and a path that sets neither is drawn as before (butt ends, mitred corners). The CPU, the GPU and the embedded renderer all draw them. `Path::dashed` keeps them on the dashes, and with a round or square cap a dash of no length is a dot, so `path.with_cap(LineCap::Round).dashed(&[0.0, 8.0], 0.0)` is a dotted line.
- `Style::web()`: a style with the flex defaults of CSS, for someone who knows how those behave: `gap` 0 (the default is 12), `shrink` 1 (the default lets children overflow) and `align_items` stretch (the default keeps a child's own size across). Everything else is the default and is set with the usual methods. `Style::default()` is unchanged; changing its gap and shrink waits for 0.2.0.
- `Ui::window_buttons_with` and `WindowButtons`: the caption buttons of a window the application draws the frame of, at a size of its own. They were fixed at the system's 46 by 30; `WindowButtons::new().width(52.0).height(Length::Percent(1.0))` makes each button as tall as the title bar, so the hover reaches its top and bottom. `ui.window_buttons` is what it was. The areas Windows is told about for its tooltips and snap layouts follow the buttons' bounds, so they grow with them; that part was not tried on Windows.

### Changed

- Input that handlers answered in full (a click on a button with `on_click`, an activation from the keyboard or a screen reader) no longer marks the view stale on its own. It runs the view through the messages it sends, as before, unless the application's `view_state` is unchanged. An application that does not implement `view_state` sees no difference. Input that nothing answers still waits for the declaration that reads it.
- Scrolling a long list costs what is in view and no more. A wheel step that moves only plain scroll areas no longer runs the view again, unless the last declaration read a scroll offset, as a virtual list or a property grid does. A node that its ancestors clip away is not painted, nor is anything inside it, until it scrolls into view. Measured on a list of 5,000 rows (a label, a button and a check box each) in a 400 px scroll area, a scroll step went from 65 to 87 ms to about 4 ms, and the first frame from about 290 to 330 ms to about 230 ms (on one machine, over several runs); a virtual list is unchanged at under 1 ms. A node that is animating, has a transform, a shadow or less than full opacity is still painted where it is clipped, since it can draw outside its clip. What was in the scene before is not: a scene of a scroll area no longer holds the rows it clips away, so a test that counts primitives or looks for the text of a row far down a list sees fewer, and a test of a view that reads a scroll offset through `Ui::context` sees it on the next frame that declares.

### Fixed

- Choosing the radio button that is already chosen, by a click, Space or an assistive Activate, no longer sends its message. Nothing changes, and a web page's `change` event and a Qt `toggled` do not fire either. A handler that counted on being told again gets nothing; the chosen option is already in the state.
- An explicit pixel size is held to its own minimum and maximum before the layout engine sizes the parent from it. A container with no size of its own was as tall (or wide) as the size its child asked for, not the size the child ended up: a child with `height(100)` and `max_height(25)` was 25 tall inside a parent that was 100 tall. CSS gives 25 for both. Content with a maximum, such as a scroll panel, was not affected, and nothing changes for a size inside its limits. Found by the parity bench against Chromium.
- Choosing the item that is already chosen in a `combo_box`, with a click or with Enter, no longer sends `on_choose`. Nothing changes, and a web page's `<select>` does not fire `change` either, as with the radio button. A handler that counted on being told again gets nothing; the chosen item is already in the state.

## [0.1.8] - 2026-11-23

### Added

- Fields bound to the state. `app::bind` writes the value a widget reports into the state, and `app::change` is a message that changes the state and needs no name. Give the message one variant that holds an `app::Action` and a `From` for it; a field then needs no variant and no arm in `update` of its own. A bound field whose setter captures nothing allocates nothing when it is declared. See `examples/bindings.rs` and "Fields without messages" in [state](docs/state.md).
- A selectable label selects the word under the pointer on a double click and its paragraph on a triple click, and Shift with Up or Down extends the selection by a line, keeping the column. Up and Down alone still scroll. The word or paragraph stays selected while the pointer is dragged, and the drag extends from it by character in either direction; a press with Shift always extends the selection, whatever its place in a quick row.
- For contributors: benchmarks and a profiling runner in the new `glassmere-bench` crate (not published). `cargo bench -p glassmere-bench` times 24 headless scenarios and compares them against a saved baseline, and its `profile` binary writes a flamegraph, runs a fixed number of steps for a tool that counts instructions or allocations, and with `--fingerprint` hashes what every step left. See [measuring and profiling](docs/profiling.md).

### Changed

- On Linux and the BSDs `AppOptions::reduced_motion = false` now follows the system: animations are skipped when the `enable-animations` setting of GNOME, and of the desktops that follow it, is off, as they already are on Windows. To read it the host runs `gsettings get org.gnome.desktop.interface enable-animations` as a child process on a background thread, at startup and at most once a second when a window gains focus, and only where a session bus exists. It is not run when the option is already true. An application that must not start processes calls `follow_system_reduced_motion(false)` (in `glassmere-winit`, re-exported by `glassmere`), or the user sets `GLASSMERE_SYSTEM_MOTION=off` in the environment, and then the option alone decides, on every system. KDE Plasma's own animation setting and macOS are not read. Checked against the output of `gsettings`, not in a GNOME session.
- Two presses on one spot of a selectable label within 400 ms and 4 px are a double click, as in a text area. A test with a fixed clock that presses the same spot twice now gets a word selected: call `Context::set_now` between the presses to keep two single clicks.
- A stylesheet, and a file read through `Ui::watched_text`, `Ui::watched_bytes`, `LiveMarkup` or the designer, shows a change in about a tenth of a second; it could take half a second, and up to a second in a window that kept receiving events. The host looks at these files every 100 ms for two minutes after the window opens or one of them changes, and every 500 ms after that, so an idle window that follows a file wakes ten times a second during those two minutes. A changed file is read once it has been unchanged for 40 ms, so the first change after two quiet minutes takes up to 540 ms. Image files are still looked at every 500 ms, and a window that follows no file is not woken.
- The CPU renderer keeps a photo it has filtered down for 120 frames after it was last drawn, up to 64 MiB of them; it dropped one after two frames. Hovering over a thumbnail or repainting a gallery no longer filters the photo again, and the renderer can hold up to 64 MiB more.
- Children that leave a parent in the same frame are removed in the order they had among its children, so exit effects and damage rectangles come in the same order on every run. In 0.1.7 that order could differ between runs.
- Frames cost less. Measured with the new benchmarks on a form of 1,200 widgets: a frame with no input takes half the time, declaring the form again unchanged 40% less, repainting or laying out every row 40 to 50% less, and scrolling a million-row table or a 100,000-node tree 20 to 30% less. Two further passes, counted in instructions on the same scenarios, took 91% off a frame in which the pointer moves to another widget and then 21 to 29% off declaring, repainting, laying out and scrolling the form. The CPU renderer repaints a damaged row in a quarter of the time and paints the whole form in under a third of the instructions. A frame that moves the pointer over the form makes about 20 allocations where it made about 1,600. A custom `TextMeasurer` is asked less often: once per width for a wrapped text within a layout pass. The CPU renderer can hold shaped text that has left the screen until its next whole frame, which it paints once the cache holds more than twice the blocks of the last whole frame plus 256, or more than 64 KiB of text beyond what that frame held.
- Typing in the code editor or a text area no longer reads the whole document on every keystroke to find its widest line. In a 40,000-line file a keystroke went from 8.5 ms to 37 µs.
- A stylesheet or watched file is no longer read while it is being written. A save that truncates the file and then writes it, or removes it and creates it again, within 40 ms no longer empties the sheet, shows half of it or reports a missing file. A file that is empty or missing is read only 500 ms after the change was first seen, and only if it is still so, so a save that leaves it empty for a moment is not shown; a file still changing 500 ms after the change was first seen is read as it is.
- A change to a stylesheet, watched file or image file that kept the modification time but changed the size is now seen, as when two writes land within one tick of the file system's clock.
- With a screen reader running, a rich editor no longer works out what is read of every block on every accessibility update, only of the blocks that changed. In a document of 2,000 paragraphs an update went from about 11 ms to about 1 ms. The tree it publishes is the same, and still grows with the document.
- A large photo drawn at under half its size is filtered faster, in both renderers, and the result is byte for byte the same. On one machine (four cores at 2.1 GHz) the CPU renderer first draws a 3 MP photo at 150 by 100 in 9 to 10 ms where it took 17 ms. The first draw of a very large photo is still one slow frame.
- Painting a line of text at least as tall as the box it is in could panic, at positions where rounding left no room to place it, as in a dense grid cell or a tightly packed column. It no longer does, and the line is drawn from the top of the box.
- A number input whose `min` is above its `max`, or whose bound is not a number, no longer panics; the lower bound wins, as it does with `NumberOptions::range`. Markup reached it with `number "Size" { min: 10; max: 5 }`, which is how a range stands halfway through typing it.

## [0.1.7] - 2026-11-18

### Added

- Markup: a view can be written in a `.glass` file and read while the application runs, behind the `markup` feature (`glassmere::markup`, the new `glassmere-markup` crate). See [Markup and the designer](docs/markup.md) and `examples/markup.rs`.
  - Elements for the layout containers and the basic controls, stylesheet properties and classes on any element, expressions over the application's `Values`, `if`, `for`, components with parameters, `on-*` events and two-way `bind`.
  - `Markup::parse` for a view compiled into the binary, and `LiveMarkup` for one that follows its file on disk and keeps the last version that parsed.
  - Errors carry the line, the column and what was expected.
- `glassmere-designer`, a live preview and visual editor for markup files: an outline, picking an element in the preview, editing its text, class and properties, adding, moving and deleting elements, test data and an event log. Every change is written back to the file. `editors/vscode` adds syntax highlighting and a preview command to VS Code.
- Embedded: `glassmere-core` and `glassmere-scene` build for `no_std` targets with `alloc` when their new default `std` feature is off, and the new `glassmere-embedded` crate renders to a plain pixel buffer. See [Embedded](docs/embedded.md).
  - `EmbeddedRenderer` paints a scene into a `Framebuffer` of `Rgb565`, `Rgb888`, `Xrgb8888`, `Gray8` or `Mono` pixels: a whole frame, a band of one or only the damaged rectangles.
  - Bitmap fonts built in (6x13 and 9x18, regular and bold, about 35 KiB), with a `TextMeasurer` that agrees with them.
  - `EmbeddedUi` runs an `App` from a firmware loop: touch and key input in, the time from a hardware timer, damage out.
  - `examples/embedded-firmware` is a firmware crate checked for `thumbv7em-none-eabihf`, and `examples/embedded.rs` shows it in a window. The `embedded` feature re-exports the crate as `glassmere::embedded`.
- `Style::set_property` sets one property from its stylesheet name and value.
- `Ui::context` reads the tree as the previous frame left it, for hit tests from a view.

### Changed

- `glassmere-core` and `glassmere-scene` have a `std` feature, on by default. A dependency on either with `default-features = false` now has to ask for `std` to keep threads, files, channels and the text editors. The `regex` feature of `glassmere-core` implies `std`.

### Fixed

- An event that reaches an event area over content that does not react to it is handled at once. Before, the area's message waited for the next unrelated event, such as the pointer leaving the window.
- On Windows, the system's minimize, maximize and close buttons work in a window that does not draw its own. Before, their clicks were kept from Windows.
- A maximized window with a drawn title bar reacts to the pointer in its top 8 pixels. Before, the resize edge covered them.
- A line of text taller than the room its box leaves for it is no longer cut at the descenders, as in a grid cell.
- Checkboxes and radio buttons draw their marks as shapes, so they no longer depend on the font having the glyphs.
- A menu separator is a rule across the menu instead of a row of dashes.
- The close button of a tab and the labels of the rich text toolbar are centred, the strip beside a grid's sideways scrollbar is filled, and the "Value" header of a property grid clears the divider.
- A markup file may start with a byte order mark.

## [0.1.6] - 2026-11-15

### Added

- Basic controls, each taking a spec with `new(label)` and `style(..)`, and shown in `examples/controls.rs`:
  - `Ui::progress`, a bar for a value from 0 to 1, or an indeterminate one for `None`.
  - `Ui::spinner`, a busy indicator.
  - `Ui::switch`, an on and off toggle whose thumb eases with the style's transition.
  - `Ui::collapsible`, a header that shows or hides the content under it. The application owns the open state.
  - `Ui::link`, underlined text that sends a message.
  - `Ui::range_slider`, a slider with two thumbs that cannot cross.
  - `Label::selectable`, a label whose text can be selected and copied.
- Stylesheet variables and nesting. `--name: value` declares a variable and `var(--name)` or `var(--name, fallback)` uses it. A class may contain `&:state` and `&.name` blocks. Both work in files and in `style_sheet!`.
- Animated GIF, WebP and APNG play in image widgets. `Image::animated` builds one from `ImageFrame`s, and `Image::frames` and `Image::loops` read it back. A background image shows the first frame.
- Rows of a list or tree can differ in height: `ListModel::row_heights` returns a `RowHeights`, and `TreeModel::set_row_height` sets one row of a tree. Scrolling, paging and the scrollbar follow the real heights.
- Property grid:
  - A grid with a `height` declares only the rows in view, however many properties there are. Its rows and group headers are then 44 px high.
  - Several objects can be edited at once: `PropertyGrid::mixed` shows "Mixed" where they differ, and `#[derive(Properties)]` generates `properties_many`. A `flatten` group shows the first object's rows unless it is `#[property(flatten, many)]`, which needs `properties_many` on the nested type.
  - A fieldless enum that derives `PropertyChoice` is edited as a drop-down of its variants.
  - An `Option<T>` field is edited as `T` beside a box that sets or clears it, through `PropertyGrid::optional`.
- `Ui::calendar`, a month grid, and `Ui::date_picker`, a field that opens one, both on `Date` with `min`, `max` and the first weekday. `Date::new` checks a date, `Date::weekday` returns the new `Weekday`. `today` marks a day with a dot and is where a calendar without a selection starts. Month and weekday names are catalog keys, with German and Czech in `glassmere-fluent`. See `examples/dates.rs`.
- `Ui::command_menu` and `Ui::command_context_menu` show a `Menu` with separators and nested submenus, as a menu button and as a context menu. Their commands are sent the way `Ui::menu_bar` sends them.
- `Ui::tooltip_with` takes a `Tooltip` with a placement (`TooltipPlacement`: auto, above, below, before or after), a delay and a style. A placed tooltip flips at the window edge, and before and after mirror in a right-to-left window.
- `GridModel::footer` gives a data grid rows pinned under its body, for totals.

### Changed

- A tooltip also shows when its widget gets the focus from the keyboard, and hides on blur, on Escape or on a key that changes the value. A tooltip shown this way takes that Escape.
- A tooltip shows sooner when the pointer moves to it right after another one was on show.
- A submenu opens after the pointer has rested on its row for 200 ms, and stays open while the pointer crosses other rows on the way to it. A click, Enter and the arrow keys open it at once.

### Fixed

- A dock panel keeps its scroll position and undo history while another tab of its group is selected. Before, selecting another tab rebuilt the panel's content.
- A press on empty space outside a context menu removes it at once. Before, it could stay painted until the next redraw.
- A submenu that fits on neither side of its row in a narrow window stays inside the window and clear of the row that opened it, instead of covering its parent menu.

## [0.1.5] - 2026-11-14

### Changed

- Regex find matches across lines, and `^` and `$` match at the edges of every line. Before, `$` matched only at the end of the last line. A class that excludes a character, such as `[^x]*`, can now run over a line break. A plain query that contains a line break matches across lines too.
- Damage from `Context::damage_regions` is up to eight rectangles; changes that overlap or lie within 8 px share one. Both renderers repaint each on its own, so a custom wgpu draw is called once for each region it meets.
- An image drawn at under half its size is filtered down in halving steps, in linear light, before it is sampled, in both renderers. It no longer shimmers, and a large image shown small takes a small texture.

### Fixed

- A dock panel keeps its focus, scroll position and undo history when the layout changes around it: when its group moves into a split, its tab moves to another group, it floats or docks, or a neighbour closes. Before, any of these rebuilt the panel's content.
- A tab strip with more tabs than fit shows a scroll button and a shade at each side that has hidden tabs, in `Ui::tabs` and in dock groups. A held button keeps scrolling.
- In a data grid, Up, Down, PageUp, PageDown and the wheel step a number cell being edited by the column's step, and the editor reports as a spin button.
- `TextDocument::find_all_regex` returns char ranges. It returned byte offsets, so matches after any non-ASCII character were misplaced.
- The code editor's horizontal scrollbar no longer changes length as the view scrolls past lines of different widths.
- Several arrow, Home, End or page presses between two frames each move the caret in the rich editor, and visual left and right in a text area. Before, they moved it one step in total.
- `Style::base_direction` forces the paragraph direction in text fields, text areas, the code editor and the rich editor. Before, editors ignored it.
- The rich editor reshapes only the blocks an edit changed, also after a block is inserted or removed before them.
- Two changes far apart no longer repaint the box between them, and an exit animation repaints only where it is drawn instead of the whole window.
- An image with an embedded ICC profile for RGB or grey pixels (PNG, JPEG, WebP) is converted to sRGB when it is decoded, so a Display P3 or Adobe RGB photo no longer looks oversaturated or dull. `glassmere-image` now depends on `moxcms` directly.
- The yanked `async-executor` 1.14.0 in `Cargo.lock` is replaced with 1.14.1.

## [0.1.4] - 2026-11-14

### Added

- Screen readers can read and move through editor text. Text fields, text areas, the code editor and the rich editor publish one text run per visual line, with character extents and word starts, and they publish the caret and the selection.
  - The platform can move the caret or set the selection, as `Action::SetSelection` in core.
  - `Context::editor_text` returns what is published.
  - Password fields publish no text.
- `TextInput::password_with_reveal`, a password field with a button beside it that shows the text and hides it again. A press on the button leaves the keyboard with the field. The button is as wide for one word as for the other, so the field keeps its width. The button's texts are the catalog keys `glassmere-password-show`, `-hide`, `-show-name` and `-hide-name`, with German and Czech in `glassmere-fluent`.
- Grid layout features:
  - `Style::row_gap` and `column_gap`. `gap` still sets both.
  - `Track::AutoFill` and `Track::AutoFit`, written `repeat(auto-fill, ...)` in a stylesheet.
  - Dense auto-flow through `Style::auto_flow` and `AutoFlow`.
  - Named template areas: `Style::areas` on the grid, `Style::area_name` on a child.
  - `GridArea::auto_span` for a child that auto-flow places across several tracks.

  The stylesheet has the same properties: `row-gap`, `column-gap`, `auto-flow`, `areas`, and `area: <name>`.

### Changed

- A `GridArea` line of 0 leaves that axis to auto-flow. Lines are 1-based, and 0 used to be read as line 1.
- Text areas, the code editor and the rich editor report `Role::MultilineTextInput` instead of `Role::TextInput`.

### Fixed

- A command picked in a `Ui::menu_bar` menu takes effect at once. Before, the application heard of it only with the next input, such as a pointer move.
- A submenu inside a menu of `Ui::menu_bar` opens beside its row, to any depth, instead of being drawn as a heading with its items indented under it. It opens on hover, on a click, on Enter and on the arrow key that points the reading way; the other arrow key and Escape go back out one level. It opens on the other side of its row where the window ends.
- A tab strip with more tabs than fit scrolls instead of cutting them off, in `Ui::tabs` and in dock groups. The wheel (turned either way), a touch pan and the arrow, Home and End keys move it, and a tab that becomes selected is brought into view with its close button. A dock group's panel menu stays at the end of the strip.
- Dragging a selection past the edge of a single-line text input keeps scrolling it while the pointer rests there, faster the further out it is, as the multi-line editors do. Before, the text moved only as the pointer did.
- The code editor no longer marks a bracket inside a string or a comment as the partner of one in code. `Highlighter::strings_and_comments` reports where they are, `SyntectHighlighter` implements it, and `TextDocument::matching_bracket_in` is the search that takes them. A bracket inside a string or comment pairs only within it. Without a highlighter every bracket counts, as before.

## [0.1.3] - 2026-11-07

### Added

- `AppOptions::app_id`, the name the desktop knows the application by: the Wayland `app_id` and X11 `WM_CLASS`, matched against a `.desktop` file for the taskbar icon and grouping, and the name notifications are posted under. It defaults to the executable's file name. `AppOptions::resolved_app_id` returns the name in use.
- `AppOptions::icon`, the window's icon on Windows and X11.

### Fixed

- On Linux, screen readers can read text fields. A field exposes its text over AT-SPI as characters and words, with the caret and selection in it; before, Orca heard only the field's name.
- On Linux, an application with the `platform` feature no longer panics at start when the appindicator library is not installed. The tray icon is now a StatusNotifierItem served over D-Bus, so the feature needs no GTK, libappindicator or libxdo, at build time or at run time.
- A command chosen in a tray or application menu is handled at once. On Linux it waited for some other input to wake the window.
- On Linux, tray menu items no longer show a tab and the shortcut in their label.
- Windows on Wayland are no longer shown with the compositor's generic icon when a matching `.desktop` file is installed, and notifications no longer go out under the executable's name when an `app_id` is set.
- A menu button's accessible name no longer ends in the arrow drawn after its text.

## [0.1.2] - 2026-10-25

### Added

- `Context::minimize_button` and `close_button`, beside `maximize_button`; `glassmere_win32::Caption::set_minimize`, `set_close` and `take_input`, whose `CaptionInput` also carries presses, and `glassmere_win32::frame_shadow`.

### Fixed

- On Windows, a title bar the view draws behaves like the system's:
  - Its maximize button offers the snap layouts from the first hover. Before, Windows learnt where the button was only once the view had been declared a second time.
  - A click on its maximize button maximizes or restores the window.
  - Its minimize, maximize and close buttons show the system's tooltips and arrow cursor, without the cursor flickering to a hand.
  - The window keeps the system's shadow and rounded corners.
- `Ui::title_bar` is as tall as the system's caption unless its style sets a height, its window buttons sit side by side with no gap, and a `Ui::menu_bar` in it has flat headings that fit the bar.
- A press in a title bar takes focus without drawing a focus ring; moving focus by keyboard shows it again.
- A window closed from the view, as a title bar's close button does, closes at once rather than at the next event.
- The yanked `clipboard-win` 5.4.1 in `Cargo.lock` is replaced with 5.4.3.

## [0.1.1] - 2026-10-25

### Added

- `Debug` for `Store`, `Signal`, `Memo`, `TreeModel`, `CommandPalette`, `Autocomplete` and the area, widget, gesture, drag source and drop target builders; `PartialEq` for `DockAction` and `RichEditorOptions`, which also gains `Clone` and `Debug`.
- `glassmere_win32::animations_disabled()` reads the Windows "Animation effects" switch.

### Changed

- `AppOptions::reduced_motion = false` now follows the system on Windows: when animation effects are off in Windows settings, animations are skipped. `true` still forces them off.
- On Linux the clipboard also works in a pure Wayland session, through `arboard`'s `wayland-data-control` feature.

### Fixed

- Holding a press on a scrollbar track keeps paging until the thumb reaches the pointer.
- Dragging a selection past the edge of a text area, code editor or rich text editor scrolls it, and the code editor scrolls sideways for long lines.

### Deprecated

- `TextDocument::rope`, which exposes the `ropey` type; it goes in 0.2.
- `Harness::state_mut`; use `Harness::app_mut`.

## [0.1.0] - 2026-10-18

First release. What does not work yet is listed in [docs/limitations.md](docs/limitations.md).

### Added

#### App model

- The `App` trait: a plain struct with `update(&mut self, message, &mut Effects)` and a pure `view(&self, &mut Ui)`. Widgets send messages, input is resolved in batches, and the view declares at most once per batch. `run` starts it on the desktop host; `run_with` is the closure form for small programs.
- `Effects` for everything `update` asks of the framework: background jobs that can be cancelled and superseded by key, channels from other threads with coalesced wake-ups, clipboard, focus, file choosers, toasts, window commands and extra windows.
- `Component` scopes the application owns, `Ui::widget` leaves of your own with input, state, style, semantics and tests (`examples/dial-widget` builds one from outside), and optional reactive `Store` signals and memos with a dependency graph in the inspector.

#### Widgets

- Controls: label, button, checkbox, radio, slider, text input, password input, number input, autocomplete, combo box, menus, context menus, tooltips, popovers, tabs, split panes, dialogs, toasts and images.
- Virtualized lists, trees and a data grid with sorting, filtering, column resize, reorder, hide and freeze, and typed in-place cell editing, over models with stable `ItemId`s.
- Property grid with `#[derive(Properties)]`, a code editor, rich text blocks and a WYSIWYG rich text editor with Markdown persistence.
- Docking with split trees, tab groups, floating groups, detached windows and a persistable layout.

#### Layout and styling

- Retained tree with parent-scoped keys, call-site identity, keyed reconciliation, and cached flex and grid layout (tracks, areas, min/max, aspect ratio, alignment, opt-in shrinking).
- Typed `Style`, dark and light themes that follow the OS, inherited text properties, per-state overrides, stylesheets with classes and hot reload, and a compile-time checked `style_sheet!`.
- Transitions, enter and exit effects, layout animations and keyframes, composited as layers; gradients, shadows and background images with nine-slice frames.
- Scrollbars that can be dragged and whose tracks page when pressed, on both axes and in the data grid.

#### Text and localization

- Shaped text with wrapping, font families, weights and italics; single-line editing with IME, selection, clipboard and undo; bidirectional text with caret affinity and right-to-left layout.
- Fluent catalogs with plurals, run-time language switching and a compile-time checked `tr!`, plus CLDR numbers and dates behind the `icu` feature.

#### Accessibility

- AccessKit tree from the same nodes the window draws, with labels, values and actions, keyboard navigation, focus scopes, and a debug diagnostic for controls with no accessible name.

#### Platform and windows

- Native winit host with DPI scaling, multiple windows on one shared graphics device, OS file drops and drags out, touch and gestures, and `Ui::title_bar` with Windows snap layouts through the `glassmere-win32` crate.
- Behind the `platform` feature: native file dialogs, notifications, an application menu, a tray icon and file associations.
- A development runner, `glassmere-dev`, that rebuilds and restarts with app state and window kept.

#### Testing and tooling

- `glassmere-testing` harness with semantic finders, real input paths and text snapshots of the tree, layout, accessibility and scene.
- F12 inspector with node details, frame timings, GPU pass times and memory, repaint and damage overlays, CSV export and `tracing` spans, and framework diagnostics.
- A public API snapshot guarded by a test, with the stability policy in [docs/api-stability.md](docs/api-stability.md).

#### Renderers

- Renderer-independent `Scene` display list, a wgpu renderer (Direct3D 12, Vulkan, Metal, OpenGL) with a glyph and image atlas, and `CpuRenderer`, which rasterizes the same scene without a GPU and is the host's fallback when no adapter works. Both redraw only damaged pixels.
- `AppOptions::gpu` and `Primitive::Custom` hand a rectangle to an application's own wgpu drawing.
- `Primitive::Path`: filled and stroked shapes of lines and curves, tessellated by lyon on the GPU and rasterized by tiny-skia on the CPU.
