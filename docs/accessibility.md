# Accessibility

Every node carries semantics, and the host publishes them to the platform: AccessKit on Windows, macOS and Linux, from the same tree the window draws. Nothing has to be declared twice, and nothing is bolted on afterwards.

## What a node says

```rust
pub struct Semantics {
    pub role: Role,            // Button, Slider, ListBox, TextInput, MultilineTextInput, Dialog, ...
    pub label: String,         // what it is called
    pub disabled: bool,
    pub focusable: bool,       // in the tab order, and takes the keyboard
    pub value: Option<String>, // what it holds, read after the label
    pub numeric: Option<NumericValue>,  // where that sits on a scale
    pub checked: Option<bool>,   // on or off, for a checkbox or a switch
    pub selected: Option<bool>,  // the chosen one, for a radio, a tab or an option
    pub expanded: Option<bool>,  // open or closed, for a disclosure or a menu button
    pub switch: bool,            // a Checkbox reported as a switch
    pub read_only: bool,         // text that is selected and copied but not changed
    pub busy: bool,              // work whose end it cannot say: a spinner, a progress bar with no value
}
```

Built-in controls fill this in. A button's label is its text, a slider reports its value and range, a list reports its rows and which is selected, a toast is a live region so it is announced without stealing focus, a modal dialog is reported as modal, traps focus and keeps the commands and shortcuts outside it from firing; an action on what it covers is refused.

An enabled button, text field, check box, radio button, slider, combo box, menu button or tab that ends up with no name, or with only symbols for one, and has no tooltip, is reported as an `Inaccessible` diagnostic, with the path to the node. Diagnostics are on in debug builds. That is the check that catches an icon button before a user does.

## Naming things

- A control's text is its name. An icon button has none, so give it one: give the button text a label, or a tooltip, which becomes the name whenever the text has no letter or digit in it.
- A control in a `Ui::form_field` with no name of its own is named by the field's label, as a web form's `<label for>` names its input, and `NodeSnapshot::labelled_by` of the control is that label; `Harness::by_label` finds the control, not the label, when both have the name. The field's error, or else its help, is the control's description, and `NodeSnapshot::invalid` and `NodeSnapshot::required` report an error and a required field; the desktop host passes them on as AccessKit's invalid and required states.
- `VirtualListOptions::label`, `CodeEditorOptions::label` and the other options structs carry the name for controls that have no text of their own.
- Several pieces that say one thing, such as the caption, figure and note of a metric card, are one node with `Ui::named_group("Revenue: 12 EUR", style, content)`: a column that assistive technology, `NodeSnapshot`s, the inspector and the test harness report as that name alone, its content presentational. It is `Role::Label`, read as plain text; `Role::Group` is a generic container that platforms leave out together with its name. It takes no focus or input, and a widget that does inside it is a misuse, as in `button_with`. `Label::presentational()` draws a label and leaves only that text out. it has no effect on a `selectable` label.
- Labels are translated through `Ui::tr`; identities are not, which is why `Command::with_id` separates the two.

## The keyboard

Tab and Shift+Tab move between focusable nodes in declaration order. A focus scope (`Ui::focus_scope`) can trap Tab inside a panel, restore the focus to what had it when the scope goes away, and turn on arrow-key navigation among its widgets (Page Up and Page Down move about a page of the scroll view around it, Home and End to its first and last widget, so the focus stays on a row in view); a modal dialog traps Tab as well and keeps the commands and shortcuts outside it from firing. In a scope with `FocusScope::fields`, which the application turns on for a form, Enter and Shift+Enter in a single-line field move to the next and the previous field, and Up and Down to the one above or below; Tab works as ever. Arrow keys move within a group: a radio set, a list, a menu, a tab strip. Escape dismisses a popup, a menu or a dialog: a modal dialog wherever focus is, and a dialog that is not modal only while focus is inside it, as Escape in a window closes that window and not another.

Tab and Escape are never consumed by an event area or a widget of the application's own, so nothing can trap the keyboard.

Shortcuts belong to commands, which are also what a menu item and a tray entry activate, so one declaration serves all three.

## Zoom

A person with low vision often zooms instead of changing the system's scale. `Effects::set_zoom` and `AppOptions::zoom_keys` (Ctrl or Command with `+`, `-` and `0`) make the whole window bigger, text and targets together, and the accessibility tree reports bounds at the zoomed size, so a screen magnifier follows the focus to the right place. The system's own text size setting (Windows, GNOME) is followed the same way unless `AppOptions::follow_system_text_size` is off. `Ui::zoomed` and `Ui::scale_to_fit` scale one container, and its nodes too are reported where they are on the screen; give `ScaleToFit` a `min_scale` that keeps the text readable. See "Windows" in [platform](platform.md).

## Typing

IME preedit is shown inline and committed as one undo step; the host tells the platform where the caret is so the candidate window follows it. Bidirectional text has a caret with affinity, and `CaretMovement` chooses whether Left and Right move on screen or in reading order.

### Reading and moving through text

A text field, a number field, a text area, a code editor and a rich text editor publish their text the way a screen reader navigates it, not only as one `value`:

- `Context::editor_text` returns the shaped lines of an editor: for each visual line its text, its box, its direction, the length, position and width of every character (a grapheme cluster), and where its words start in the line. It walks every declared line, so it is not part of `NodeSnapshot`, which the host reads for hover and cursor on every frame; the accessibility adapter asks for it per editor when it builds the tree and when it receives `SetTextSelection`. The host turns each line into a text run child of the editor, cuts a line of more than 255 characters into linked runs, and sets the editor's text selection from the selection of the result.
- A run's id is made of the editor, the paragraph, the wrapped line in the paragraph and the piece of a long line, not of its place in the list, so a line keeps its id when other lines scroll in or out of a text area's window. Inserting a line above renumbers the paragraphs below it, so those ids do change.
- A single-line field is a `TextInput` (a `SpinButton` for a number field). A text area, a code editor and a rich editor are a `MultilineTextInput`: one run per line, and a wrapped paragraph of the rich editor has one per visual line. The line break at the end of a paragraph is a character of the run, as the platform expects.
- The caret is the selection with `anchor == focus`. While an IME composes, the caret is after the preedit text; a single-line field puts it where the input method says its cursor is inside the preedit text, when it says. An editor with several cursors reports the primary one.
- A text area and a code editor declare only the lines around their view, so only those are readable; scrolling declares others. The selection is reported only when both of its ends are in declared lines, and `SetSelection` is refused unless both ends are, because an end outside the window cannot be told from its edge.
- `SetSelection` is refused while text is being composed, in a field, a text area and a rich editor alike.
- A password field is a `PasswordInput` that reads as bullets. It has no text runs, no selection and no word boundaries, so nothing is read by character or word and no character of it reaches the platform.
- A screen reader that moves the caret or selects sends `SetTextSelection`, which becomes `Action::SetSelection { anchor, focus }` with `EditorPoint`s (a paragraph and a byte offset in it) and moves the caret the way a click and a shift-click would. A text area and a rich editor apply it through their ordinary ops, so the application's `update` sees it as `TextOp::Pointer` or `RichOp::SetCursor`.

## Testing it without a screen reader

```rust
let mut harness = Harness::app(size, app);
harness.run();
assert_eq!(harness.by_label("Save"), harness.find(&["toolbar", "save"]));
assert!(harness.snapshot_accessibility().contains("Slider \"Gain\" number=70.0"));
harness.action(harness.by_label("Save"), Action::Activate);
harness.run(); // an action is handled by the next batch
```

`snapshot_accessibility` prints the whole tree with roles, names, values, numbers, checked, selected and expanded states, live regions, descriptions, keyboard shortcuts, the invalid, required and modal marks, the place in a list, grid or tree, drag state, a text selection and what has focus, which is what a snapshot test should assert on rather than pixels. `by_label` finds a node the way assistive technology would, so a test that cannot find a control is a control a screen reader cannot find either.

`Action` is the platform's vocabulary: `Focus`, `Activate`, `Increment`, `Decrement`, `Expand`, `Collapse`, `SetText`, `SetNumber`, `SetSelection`, `ScrollBy`, `ScrollTo`, `ScrollByX`, `ScrollToX`, `ScrollIntoView`, `StartDrag`, `Drop`. It is how assistive technology drives the window and how the tests do.

### Contrast

```rust
assert_eq!(my_theme.contrast_issues(), []);
```

`Theme::contrast_issues` checks the token pairs the built-in controls draw one on the other against the WCAG 2 AA minimums: text on every background it appears on, a link's `accent` and the `window` colour on `danger` (the text of a refused grid edit) at 4.5:1, the focus ring, the `track` (the groove of a slider or progress bar, an off switch, a field's edge) and the `thumb` on the window and surfaces, and the `track` on popups, at 3:1, the accent bar of a selected row on `selection`, `row` and `row-alternate` (see [styling](styling.md#theme)), the focus ring on popups and rows and the toast marks `success`, `warning` and `danger` on a popup at 3:1, and `danger` as a field's error message on the window and surfaces at 4.5:1. Each `ContrastIssue` names the two tokens, their ratio and the minimum. The built-in themes have none; a test like the one above keeps a custom theme or a stylesheet's `token` lines from drifting below them. For colours of your own, `Color::contrast_ratio` gives the ratio of any two.

Text is never drawn on `track` itself. The fill behind inline code, a rich editor's code block, the header of a property grid's group and an image that has not loaded is `track` half way from the window (from `control` in a rich editor), which keeps the text on it at 4.5:1 in the light and dark themes and 7:1 in the high-contrast ones; a test renders them in all four themes and checks the text on each fill.

### High contrast

`Theme::high_contrast()` (black and white, with yellow `accent` and cyan `focus`) and `Theme::high_contrast_light()` are the themes for people who need more than AA. Text, including text on `selection`, is at least 7:1 (WCAG AAA); the focus ring, `track`, `thumb` and the popup border are at least 3:1 on what they sit on. The tests check both ratios. The fills of controls are the same as the window, so they cannot show their edge by colour; while the high-contrast theme is shown by the host, `Context::high_contrast()` (`PaintCx::high_contrast()` in a widget's paint) is true and a button, text field, text area, rich editor, combo box or menu button with no `border-color` of its own gets a 2 px edge in the `track` colour. The other themes give a text field, text area, rich editor and combo box a 1 px edge in `track`, which is at least 3:1 on the window, surfaces and popups in all four built-in themes.

The winit host shows `Theme::high_contrast()`, or `Theme::high_contrast_light()` when the system's contrast theme is a light one (High Contrast White, Desert), in place of the application's theme while the system's high-contrast setting is on, with the tokens of an installed stylesheet on top (its `theme` line, if any, is not used then). That is on by default; `follow_system_high_contrast(false)`, called before `run`, or `GLASSMERE_SYSTEM_CONTRAST=off` in the environment turns it off, for an application with a high-contrast look of its own. While it is shown `Effects::set_theme` does not change the theme and `AppOptions::background` is not used, and the application's own theme comes back when the setting ends. A view that draws for itself adapts by reading `ui.theme().name`, which is `high-contrast` or `high-contrast-light` then. A harness or host of your own calls `Context::set_high_contrast`. `examples/theming.rs` has buttons that preview both themes. `Effects::set_theme` changes the colours only, as the border comes with the system's setting, so the example gives its own buttons and field an edge of their own while a high-contrast theme is shown.

## A widget of your own

Fill in `Semantics` and it is announced like anything else: `focusable` puts it in the tab order whatever its role, `value` and `numeric` are what is read out, and a role that is pressed (`Button`, `Link`, `Checkbox`, `Radio`, `Tab`, `MenuButton`, `MenuItem`, `Option`) opts into the same activation path as a built-in button. `checked`, `selected` and `expanded` carry the state a screen reader reads out, so a painted checkbox is announced as a checked checkbox and not as a button. `read_only` and `busy` are passed on as AccessKit's read-only and busy states. A dial that reports neither value nor numeric is a dial that says nothing; `examples/dial-widget` shows one that does. A widget with `numeric` and a handler hears what assistive technology asks of a slider as `UiEvent::SetNumber`: the number it sets, or the declared one moved by `step` and kept in `min..=max`.

## What has not been checked

The tree is checked by tests, by UI Automation scripts on Windows, and over AT-SPI on Linux. Speech and navigation with a real screen reader (NVDA, Narrator, VoiceOver, Orca), including reading text by character, word and line, have not been exercised by hand, and neither has the platform layer on macOS; [limitations](limitations.md) lists what is exposed and the rest.

On Linux the tree is published only while the desktop says a screen reader is running. To inspect it with Accerciser or a script and no screen reader, set `org.a11y.Status.ScreenReaderEnabled` (and `IsEnabled`) on the session's `org.a11y.Bus` to true before starting the application, and back to false afterwards.
