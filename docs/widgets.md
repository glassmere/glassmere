# Building a widget

There are three ways to add something to the framework, and the first one that fits is the right one.

## The built-in controls

All of them are methods of `Ui`, listed with their signatures in the API snapshot. Most are declared by the `UiWidgets` trait from `glassmere-widgets`, so a view that calls them has `use glassmere::UiWidgets;` (or `use glassmere::*;`). The ones that send something take the message, or a function that builds it, beside the value they show.

| Kind | Methods |
| --- | --- |
| Layout | `row`, `column`, `grid`, `container`, `scroll`, `split`, `responsive`, `responsive_size` (width and height), `zoomed` and `scale_to_fit` (one container at its own scale), `focus_scope`, `enabled` |
| Forms | `form_field` |
| Colours | `color_picker`, `color_button` |
| Text and values | `label` (`Label::selectable` lets its text be selected and copied), `rich_text`, `text_input`, `number_input`, `autocomplete`, `checkbox`, `radio`, `slider`, `combo_box`, `progress`, `spinner`, `switch`, `collapsible`, `link`, `range_slider`, `calendar`, `range_calendar`, `date_picker`, `date_input`, `time_input` |
| Editors | `text_area`, `code_editor`, `rich_editor` (see [text](text.md)) |
| Collections | `virtual_list`, `tree_view`, `data_grid`, `property_grid` |
| Overlays | `dialog`, `popover`, `tooltip`, `menu`, `command_menu`, `context_menu`, `command_context_menu`, `command_palette`, toasts through `Effects::toast` |
| Panes | `tabs`, `tabs_close`, `split`, `dock`, `dock_window` (see [state](state.md)) |
| Windows | `title_bar`, `window_buttons` (size and colours with `WindowButtons`), `resize_frame`, `menu_bar`, `toolbar`, `tool_button`, `tool_separator`, `status_bar` (see [platform](platform.md)) |
| Media | `image`, `image_file` |
| Input | `drag_source`, `drop_target`, `gesture_area`, `event_area` |
| Your own | `component`, `widget`, `custom`, `gpu_view`, `map`, `keyed`, `memo` |

`Ui::focus_scope(FocusScope { fields: true, ..FocusScope::default() }, style, ..)` gives a form its keys. Enter in a single-line text field moves to the next field of the scope in Tab order and Shift+Enter to the previous one, except from a field with an `on_submit` message, which keeps it, and from the last field. Up and Down move to the field above or below, except where they have a use of their own: a number field steps, and an autocomplete or time field opens its list on Down. Combo boxes, date pickers, check boxes and switches are moved to and keep all their keys. The option is independent of `arrows`; see `FocusScope::fields` for the rules, and `examples/dialogs.rs` for a form.

`dialog` and `popover` panels have a look of their own where their style leaves it unset; `DialogOptions::bare(title)` and `PopoverOptions::bare()` take the style exactly instead. A popover opens below the widget declared before it, or on the side `PopoverOptions::placement` asks for (see [styling](styling.md)). `examples/panes.rs` has one beside its button.

`calendar` is a month of days to pick one from, and `date_picker` is a field that shows a date and opens the same calendar in a popup. Both take an `Option<Date>` and send the day picked, and their builders (`Calendar`, `DatePicker`) carry a `min` and a `max`, which disable the days outside them, the `first_weekday`, and `today`; `DatePicker` also has a `date_style` for the field and a `placeholder`. The framework has no clock, so the application tells the control what today is with `today(date)`: that day gets a dot in the accent colour, which stays on a selected day, a dimmed one and one that cannot be picked, and a control without `today` marks nothing. How the days look is a `CalendarLook`, which `Calendar`, `RangeCalendar` and `DatePicker` (for its popup) take with `look`: `day_size`, `gap` and `day_radius`, `selected` for the paint of the picked day and `selected_font_weight` for its weight, `between` for the band of a range and `joined(false)` to fill each of its days on its own instead, with the gap between them, `today` for the colour of its mark and `today_ring` for a ring in place of the dot, `weekday_font_size` and `weekday_height` for the row of the weekday names, `arrow_font_size` for the arrows beside the month's name, and `outside_days(false)` to leave the cells of the months beside empty, still in six rows. What it leaves out is as without one. The month on show is the control's own: it starts at the selection, or at `today` when there is none, or else at `min`, or else in January 2000, and the buttons beside its name and the keys move it (`Ui::calendar_month` lets the application own the month instead; see below). The arrows move by day and week (Left and Right follow the reading direction), Page Up and Page Down by month, Home and End to the ends of the week, and Enter or Space picks. A date picker opens on a click, Enter, Space or Alt+Down, keeps the keyboard itself and forwards the keys to its popup, and Escape closes the popup without a pick. Month and weekday names are built-in messages (`glassmere-month-1` to `glassmere-month-12`, `glassmere-weekday-1` to `glassmere-weekday-7`, `glassmere-weekday-short-1` to `glassmere-weekday-short-7`, `glassmere-calendar-title` and the two month buttons' names), so a catalog translates them like the rest, and a day is named for assistive technology as `Ui::format_date` writes it in the `DateStyle::Long` style.

`Ui::range_calendar(RangeCalendar::new("Period").months(2), range, on_pick)` picks a range of days: `range` is an `Option<DateRange>` (an ordered, inclusive pair of dates, `DateRange::new(a, b)` orders them) and `on_pick` gets the finished `DateRange`. The first click or Enter sets one end, which the calendar keeps like its month; the second sends the range, and the earlier of the two days is the start whichever came first, so the same day twice is a one-day range. While one end is set, the days up to the pointer or the keyboard cursor preview the range, and Escape drops the end without closing a dialog or popup around the calendar. `.months(n)` shows `n` months side by side, moved together by one pair of buttons, and a range is drawn through every month it crosses, also those not shown, with a day of a neighbouring month in the grid drawn once. Both ends look as a selected day does of `calendar`; the days between sit on a band of the selection colour (mirrored in a right-to-left window) with text of at least 4.5:1 in the four built-in themes. The builder takes `style`, `look`, `min`, `max`, `first_weekday` and `today` as `Calendar` does, and the keys of `calendar` work, going on into the next month shown and turning the page by one at the last. Only a day within `min` and `max` can be an end, so a range the user picks never holds a disabled day; a range the application passes that reaches outside them is drawn in full. A screen reader hears "range start", "range end" and "in range" after a day's name, "range start and end" for a one-day range, and, once one end is set, "Range from ..., pick the last day" (the built-in messages `glassmere-calendar-range-*`, translated into Czech and German). `Ui::calendar_month(calendar, selected, month, on_pick, on_month)` is `calendar` with the month in the application's hands: the calendar shows the month it is given, the buttons and the keys that leave it send `on_month` with the first day of the month asked for, and a pick sends only the day; two calendars given one `month` turn together. `Ui::range_calendar_with(calendar, range, on_change)` sends every `RangePick` instead: `Start(date)` for the first end, `Range(range)` for the second, and `Cleared` when the first is dropped, by Escape, by another `range` given to the calendar or by limits that disable its day, so that an application with an Apply button can disable it while one end is set. `Ui::range_calendar_month(calendar, range, month, on_change, on_month)` is that with the month in the application's hands, as `calendar_month` has it: a range of a whole year can open on the month of today, and a preset can bring a month along with its range. A preset of the range the calendar already has changes nothing in it, so a first end set before would stay; declare the calendar under a key that changes with each preset. `examples/dates.rs` has a two-month period picker with such a button and presets.

`Ui::date_input(DatePicker::new("Due"), value, on_change)` is a date that can be typed: a text field showing the date in the locale's short form, beside a button that opens the same calendar as `date_picker`, with the same `min`, `max`, `today`, `first_weekday` and `look`. What is typed waits for Enter or for leaving the field, which send `on_change(Some(date))` when the text reads as a date that can be picked: three numbers in the order the locale writes its short dates (`9/21/2026` in en-US, `21. 9. 2026` in cs-CZ, `2026-09-21` without an installed format), or year, month and day whenever the first number has four digits. The year has four digits, or two where the locale writes two (en-US), which is then the year nearest `today`; until then the year is still being typed. Clearing the field sends `on_change(None)` the same way, and a pick from the calendar sends the day at once. `Ui::time_input(TimeInput::new("Start"), value, on_change)` is a time of day written as the locale writes times; it takes `14:05`, `14.05`, `1405`, `9`, `2pm` and `2:05 p.m.`, with seconds when `TimeInput::seconds` is on, and while it has focus it lists the day's times `TimeInput::step` minutes apart (30 by default, 5 at the least), those that start with what is typed once something is; Down opens the list. Both keep what is typed while they have focus and write the value as the locale does once it is sent; text that reads as no date or time sends nothing: the field keeps it while it has focus, outlined in the `danger` colour and reported as invalid with a description ("Enter a valid date.", "Enter a date within the allowed range." for one outside `min` and `max`, "Enter a valid time."; the built-in messages `glassmere-date-invalid`, `glassmere-date-out-of-range` and `glassmere-time-invalid`), and shows the value it had when focus leaves. `examples/dates.rs` has both.

`glassmere::icons` (with the default `images` feature) is a built-in set of 83 icons from [Lucide](https://lucide.dev), under the ISC licence, for the usual commands and states: `icons::save()`, `icons::open_folder()`, `icons::undo()`, `icons::search()`, `icons::settings()`, `icons::close()`, `icons::delete()`, `icons::warning()`, `icons::chevron_down()`, `icons::bold()` and the rest; `icons::ALL` lists them by name. Each returns the same `Icon` every time, decoded once, so it can be called in the view. The icons are built into the application, and their licence asks that its notice ship with it: `icons::LICENSE` is the text, to put beside the application's own notices. `examples/editor.rs` uses `icons::search()`.

Menu items, commands, tabs and tree rows take an `Icon`, a picture 16 pixels square before their text: `MenuItem::new("Find").icon(Icon::new(image))`, `Tab::new("Overview").icon(..)`, `TreeItem::new(id, "src").icon(..)` and `Command::icon`. `Icon::new` draws the image in the text colour, which suits single-colour SVG icons and follows the theme and the disabled state; `.tint(ImageTint::None)` keeps a full-colour image as it is. `MenuItem::checked(bool)` and `Command::checked(bool)` make a check item, with a mark at its start when it is on, announced as a checked menu item. When any row of a menu has an icon or is a check item, every row keeps room for one, so the labels line up. Make an icon once and clone it into the view: an image equals only itself, so one decoded in every view makes the menu or tab that holds it differ on every frame. In a native menu a checked command is a check item, which the platform shows without an icon, and a raster icon kept in its own colours (`ImageTint::None`) is shown beside other commands; a vector icon has no pixels to give, and the host does not know the colour of a native menu's text to tint one with. A list or tree of your own model draws icons from `ListModel::icon`. In a tree, a row with an icon has its text after the icon, so give every row one (a file and a folder icon) for the labels to line up. `examples/panes.rs` has a tab icon, a menu icon and a check item.

`Ui::toolbar(|ui| ..)` is a strip of tool buttons in the bar colour, reported to assistive technology as a toolbar, where the arrow keys move between the buttons as well as Tab. `Button::new("").command(&command).on_click(message)` is `Ui::command_button` with a style of your own (`.style(..)`): it takes the label, enabled state and shortcut from the command, as the user has bound it, and a menu pick of the command activates it too. The button is enabled only when the command is and `Button::enabled` says so, whichever is called first, and a command button with no `on_click` sends nothing but still takes the shortcut. `Ui::tool_button(&command, message)` is a flat button for a `Command`, and it is the command's declaration as `command_button` is: the shortcut and a menu pick of the command send the same message (except while a modal dialog is open, which ignores a command declared outside it), so a window declares each command once, in the toolbar or as a button. A command with an icon shows the icon alone, named by its label, with the label and the shortcut as its tooltip; one with `checked` is a toggle, drawn pressed while it is on and reported as pressed. `Ui::tool_separator()` is a thin line between groups, and any other widget, such as a search field, can sit in a toolbar too. `Ui::status_bar(|ui| ..)` is the strip along the bottom of the window, in smaller muted text, for "Ln 12, Col 4" or "Saved", whose items wrap onto a second line in a window too narrow for them: declare it last, and use a toast for what must be announced, since a status bar's changes are not. `examples/editor.rs` has both.

`Ui::color_picker(ColorPicker::new("Accent"), color, on_change)` is a colour chooser: a row of swatches (`DEFAULT_SWATCHES`, or `ColorPicker::swatches`), sliders for hue, saturation and brightness, a preview and a hex field. `ColorPicker::alpha(true)` adds an opacity slider and lets the hex field take `#rgba` and `#rrggbbaa`; without it every pick is opaque. Each part is a control of its own, reached with Tab and named for assistive technology ("Hue", "Hex code", a swatch by its hex code), and every change sends `on_change` with the new `Color`. The hex field takes `#rgb`, `#rrggbb` and, with alpha, `#rgba` and `#rrggbbaa`, keeps what is typed as typed while it has focus, and reads it on Enter or when the field is left: text that reads as a colour is sent (a code without alpha keeps the current opacity) and written in full, text that does not sends nothing and reverts to the colour shown before. A swatch or a slider sends at once. The colour row of a property grid has the same hex field. The picker remembers the hue and saturation that a grey or black has no trace of, so dragging the brightness to 0 and back returns to the colour it left. `Ui::color_button(picker, color, open, on_open, on_change)` is a swatch that opens the picker in a popover, with the popover's `open` and `on_open`. `examples/theming.rs` has one.

`Ui::form_field(FormField::new("Email").required(true).help("..").error(error), |ui| ..)` puts a label over the control the closure declares and a line under it: the help in muted text, or, while there is an error, the error in the theme's `danger` colour, with the control outlined in that colour, and its focus ring drawn in it while it has focus. `required(true)` adds a `*` to the label. The first control in the closure (a text input or area, combo box, date picker, check box, switch, radio button, slider or list) is the field's control, found inside rows too: it is named by the label when it has no name of its own, so `TextInput::new("")` is enough, its accessible description is the error or else the help, and assistive technology is told it is invalid and required. Glassmere does not decide what is wrong: the application checks its values, when it likes (as they change, on leaving the field, or on submit), and passes `Some(message)` or `None` to `error`. The label is keyed `$label` and the note `$note`, so the control keeps its focus and its place while an error comes and goes. `examples/controls.rs` has a required name field.

`Ui::tooltip(text)` gives the widget declared just before it a tooltip; `Ui::tooltip_with(Tooltip::new(text).placement(..).delay(..).style(..))` sets how it behaves. `TooltipPlacement` is `Auto` (below the widget, or above it with no room), `Above`, `Below`, or `Before` and `After`, the start and end sides, which mirror in a right-to-left window. A placed tooltip flips to the opposite side when it would leave the window and is always kept inside it. `delay` replaces `TOOLTIP_DELAY` for the widget, and `style` sets the bubble's `background`, `foreground`, `padding`, `radius`, `max_width` and font. A tooltip shows after the delay when the pointer rests on the widget, or when focus arrives by keyboard and stays; one the pointer brought up hides when the pointer leaves the widget and on any key; one the keyboard brought up hides when focus moves away, when a menu opens, on Escape and on a key that changes the widget's value; either hides on a press, a scroll or the window losing focus, and only one is shown at a time. Moving to a neighbouring tooltip soon after one has shown skips most of the wait. The text is also the control's accessible description.

Collections take a model rather than data: `ListModel` answers by index and by `ItemId`, only the visible range is declared, and `ListState` and `GridState` hold selection and scroll. A visible row is declared on every frame the view runs unless the model answers `ListModel::row_revision` with `Some`: the row is then left as it is until that number changes, or its index, the number of rows, its selection, the grid's cursor, focus or columns, an edit in it, or the theme, language, direction or inherited text style. Return a number that differs whenever anything the model answers for the row does, such as a counter kept beside the row and raised on every change to it, or a hash of what it shows; a number that stays the same while the row's label or cells change leaves the old row on screen. That holds for a model loaded again or replaced in the same place too, so a counter must not start over then; a model at another address is another model, whose rows are all declared. `TreeModel` gives its rows revisions itself. Rows drawn by a closure of yours (`virtual_list_with`, `tree_view_with`) are always declared, because the closure can read anything: put what is costly in them in a `Ui::memo`. Rows of a list or tree are `VirtualListOptions::row_height` high unless the model returns a `RowHeights` from `ListModel::row_heights`, which gives some rows another height (`TreeModel::set_row_height` does it for a tree); scrolling, revealing, paging and the scrollbar then follow the real heights. A list is `VirtualListOptions::height` tall unless it is told to fill: `VirtualListOptions::filling()` makes it as tall as the room its parent leaves (put it in a column with a height of its own, the window-filling one for a whole page), so the bars around it need no pixel heights. It declares rows for the whole window, so resizing never leaves a gap, and scrolls to a row by the height it was laid out at. An unselected row under the pointer is lit, its fill mixed half way to the theme's `control_hover`; the selected row, which the keyboard moves, keeps the selection's fill. A grid's columns can be resized, reordered, hidden and frozen through `GridColumns`, and the header menu's Reset columns goes back to the layout the `GridState` had before the user first changed it, frozen columns included. A header whose column does not sort looks like the others and only stays out of the Tab order. `GridModel::column_align` sets where a column's text sits in its header, body and footer (`End` for numbers, mirrored in a right-to-left window), and `GridModel::cell_style` gives a body cell a text colour, a background and an alignment of its own: a colour too faint to read on its cell is moved toward white or black, a background on the selected row or the current cell is mixed half way with the selection's or the cursor's fill, and a model that gives `ListModel::row_revision` must change a row's number when its styles change. Columns can be filtered per column, pinned under the body with total rows from `GridModel::footer`, and edited in place through typed cell editors whose values the model may refuse with a message.

A property grid with a `height` declares only the rows in view, however many properties the view names; groups, the filter and Tab to the next editor work over all of them.

`#[derive(Properties)]` turns a struct into property grid rows. Fields get an editor by type, and `#[property(..)]` sets `group`, `name`, `min`, `max`, `step`, `suffix`, `default`, `choices(..)`, `decimals`, `readonly`, `flatten` (`flatten, many` when the nested type has `properties_many`, so that its rows show where several objects differ), `with` and `skip`. A fieldless enum that derives `PropertyChoice` is edited as a drop-down of its variants (named from the variant, or `#[property(name = "..")]`), and `choices(..)` over a `usize` still works. An `Option<T>` field is edited as `T` beside a box that sets or clears it, through `PropertyGrid::optional`: setting gives the value `default` names, or a neutral one.

A grid can edit several objects at once: the view shows the first one's values and marks the rows where they differ with `PropertyGrid::mixed`, which shows "Mixed" instead of a value, and the application stores each message in every object. `Card::properties_many(&[&a, &b], grid, on)` does it for a derived struct.

## A function

Most "widgets" are a function that declares built-in ones. It needs no trait, no state of its own and no registration:

```rust
#[track_caller]
fn labelled_slider<M: 'static>(
    ui: &mut Ui<'_, M>,
    label: &str,
    value: f64,
    on_change: impl Fn(f64) -> M + 'static,
) {
    ui.row(Style::default().gap(8.0), |ui| {
        ui.label(label);
        ui.slider(label, value, 0.0..=1.0, 0.05, on_change);
    });
}
```

The function is `#[track_caller]`, so its row is identified by the line that calls it, and everything inside the row is scoped by it: the same function called from two lines keeps two separate identities, and called twice from one line, as in a loop body, the calls are told apart by order. Called in a loop over data that reorders, wrap the call in `ui.keyed(item.id.to_string(), |ui| ..)` so each row keeps its own.

## A component

When it has state and messages of its own, make it a struct and let the application own it. `Component` is the shape:

```rust
struct Search { query: String, results: Vec<String> }

#[derive(Clone)]
enum SearchMsg { Query(String) }

impl Component for Search {
    type Message = SearchMsg;
    fn update(&mut self, message: SearchMsg, _: &mut Effects<'_, SearchMsg>) {
        let SearchMsg::Query(query) = message;
        self.results = look_up(&query);
        self.query = query;
    }
    fn view(&self, ui: &mut Ui<'_, SearchMsg>) {
        ui.text_input("Search", &self.query, SearchMsg::Query);
        for result in &self.results {
            ui.label(result.clone());
        }
    }
}

// In the parent's view, and in its update:
ui.component(Style::default(), &self.search, Msg::Search);
Msg::Search(message) => self.search.update(message, &mut effects.map(Msg::Search)),
```

The framework keeps nothing for it. The struct is the state, the application holds it, and `Ui::component` gives it a stable scope and turns its messages into the parent's.

A message is built from what the view declared, so two activations of a checkbox in one batch both send `Toggle(true)` when it shows unchecked, and `update` sets the state it is told rather than flipping it; a component that must flip on every activation sends a message that carries no value.

## A widget of your own

When it draws something the built-in controls cannot, it is a leaf: `Ui::widget` hands it what it needs and takes back what it paints, and `WidgetBuilder::on_event` turns what it hears into a message.

```rust
pub fn view<M: Clone + 'static>(
    &self,
    ui: &mut Ui<'_, M>,
    label: &str,
    size: f32,
    wrap: impl Fn(DialMsg) -> M + 'static,
) {
    let (face, ring) = (ui.theme().control, ui.theme().accent);
    let widget = WidgetBuilder::new(|input: &WidgetInput| CustomWidget {
        size: Size::new(size, size),
        semantics: Semantics { role: Role::Slider, label: label.into(), focusable: true, ..Semantics::default() },
        primitives: self.paint(input, face, ring),
        input: EventArea { pointer: true, keyboard: true, capture: true, consume: true, ..EventArea::default() },
        ..CustomWidget::default()
    })
    // Pointer positions in the event are the widget's own.
    .on_event(move |event| Some(wrap(DialMsg::Heard(event))));
    ui.widget(Style::default(), widget);
}

pub fn update(&mut self, message: DialMsg) {
    let DialMsg::Heard(event) = message;
    self.apply(&event);
}
```

`WidgetInput` is read while the widget is being declared, so its `size` is what the last layout gave the node (zero on the frame it appears), `hovered`, `pressed` and `focused` are the node's state as it stands when the view runs, and `enabled` is false inside a disabled scope. The events that reach the widget go to `on_event` when the batch is resolved, with pointer positions relative to its own top left corner, and what it returns goes to `update`. `UiEvent::Activate` comes only from the keyboard and assistive technology; a pointer click arrives as `PointerDown` and `PointerUp`, and two quick ones on one spot are followed by `UiEvent::DoubleClick`, as two taps of a finger are. It comes after what the second click did, so a button in an event area sends its message first. Nothing but a pointer sends it: offer what it does another way too, as a button or a key. Every pointer event carries the `Modifiers` held (Ctrl, Alt, Shift, super), and a press or release the `PointerButton` too: `Primary`, `Secondary`, `Middle`, `Back`, `Forward` or `Other(n)`; the enum is `#[non_exhaustive]`, so a `match` on it needs a `_` arm. Only the primary button presses, focuses and clicks; a middle click or a right press is heard by `on_event` and acted on by nothing else, so `UiEvent::PointerUp { button: PointerButton::Middle, modifiers, .. }` is a middle click and `modifiers.control` on the primary one is Ctrl and click. For a widget whose role is pressed, ask for a click instead of tracking hover yourself: `WidgetBuilder::on_click(message)` sends it for a press that began on the widget and is released on it, and for Enter, Space and an assistive Activate. Drag off and let go and nothing is sent, as with a web page's `click`. `on_event` still hears the pointer events that `input` asks for, and does not hear the click again as `Activate`. `Ui::custom` takes a ready `CustomWidget` and the one message it sends when it is activated.

A widget draws shapes with `Primitive::Path { path, fill, stroke }`. `fill` is a `Fill`: a `Brush` (a `Color`, or a linear or radial ramp whose ends are in units of the path's bounds, as in `Primitive::Gradient`) and a `FillRule`, `NonZero` or `EvenOdd`. `Color` converts into one, so `Fill::from(color)` is a solid fill by the non-zero rule. `stroke` is a `Stroke`: a width and a colour, a `Join` (`Miter` up to `miter_limit` widths, `Round` or `Bevel`), a `Cap` (`Butt`, `Round` or `Square`) and an optional `Dash` of alternating drawn and skipped lengths with an offset. Build both with `..Default::default()`. `examples/paths` shows the fill rules, the brushes, the joins, the caps and the dashes.

- **Input** is what `CustomWidget::input` asks for: pointer, keyboard and scroll events reach `on_event` only when it does. The exception is `UiEvent::Activate`, which a widget whose role is one of the pressed ones hears whatever `input` says, when it has no `on_click`; `UiEvent::SetNumber` from assistive technology is heard whatever `input` says too. A widget that uses the arrow keys should capture and consume the keyboard, or the page it sits on will scroll as well. Pointer events are heard but never kept: focus, hover and press are the framework's services to the widget. A press that starts on a widget is heard until its release, wherever the pointer goes. A finger reaches a widget that hears the pointer as the same events: unless its role is pressed, the finger drives it and does not pan what scrolls around it; with a pressed role, a tap reaches it and a longer move pans.
- **Focus** is `Semantics::focusable`, for any role. A focusable widget joins the tab order and receives keys.
- **Semantics** is how it is announced. A widget that holds a value sets `value` and `numeric`; without them it says nothing to a screen reader. A widget with a state sets `checked` (a checkbox or a switch), `selected` (a radio button, a tab, an option, a button that stays on) or `expanded` (a disclosure, a menu button), and a screen reader reads it out. The roles that are pressed, `Button`, `Link`, `Checkbox`, `Radio`, `Tab`, `MenuButton`, `MenuItem` and `Option`, also opt into the activation path, so a click, Enter and Space work and `on_click` is sent; a slider or a dial is moved, not pressed, and takes `on_event`. Give a painted checkbox `Role::Checkbox` and not `Role::Button`, so that it is announced as one.
- **Cursor** is `Style::cursor`, on the widget or on a container around it: `Cursor::Pointer` for a hand, and `Grab`, `Crosshair`, `NotAllowed` and the rest. Without one, a widget that can take focus or be pressed shows the hand (`Context::set_pressable_cursor` changes it), a text field the I-beam, and anything else the arrow.
- **Style** is `ui.theme()` for the tokens, `ui.class(..)` for a stylesheet class, and the `style` argument for the node itself, which lays out like any container.
- **Paint** is a list of primitives in the widget's own coordinates: rounded rectangles, gradients, shadows, text, images, clips and layers. Clips and layers must balance.

### Smaller check boxes, radio buttons and tabs

The defaults are roomy: a check box, a radio button or a switch takes `Style::toggle()`, a padding of 6 px and a height of at least 44 px with the content centred, so one with a short label is 44 px tall and its box sits 6 px from its edge, in line with a button above or beside it. The 6 px are the room the focus ring (2 px) and its gap to the box and to the label (4 px) need. `ui.checkbox_with(Checkbox::new("Notify").style(Style::default().padding(2.0)), on, msg)` and `ui.radio_with(Radio::new("Quiet").style(..), selected, 0, msg)` take a style of your own, `ui.tabs_styled(selected, &tabs, &TabStyle::new(tab, active), on_select, content)` styles a strip (the selected tab takes `active`, so an underline or a fill is yours to give it, and `tab` can carry a hover state), and `Switch`, `Collapsible`, `Link` and `Button` take one through their builders. `Checkbox::size(side)` sets the side of the box, 18 px by default: the mark and corners scale with it, the gap to the label stays, and the row grows for a box too big for its height; radio buttons, switches and the check boxes of trees and grids keep theirs. `ui.menu_with(MenuButton::new("Actions").style(..), &items, on_pick)` and `ui.command_menu_with(MenuButton::new("Menu").style(..), &menu)` style a menu button, which is otherwise 220 px wide: `Style::button()` makes it as wide as its label, and `MenuButton::popup_width` then gives its popup and submenus a width of their own (by default they are as wide as the button). The short forms are unchanged.

### Icons from path data

A widget draws with the primitives in `CustomWidget::primitives`. For a vector icon, `Path::from_svg_data` reads the `d` attribute of an SVG path (`M L H V C S Q T A Z`, absolute and relative) with no image feature and no parser of your own, and `Path::arc_to` draws an elliptical arc as the `A` command does:

```rust
let tick = Path::from_svg_data("M4 12l5 5L20 6")?;
let mut dot = Path::new();
dot.move_to(Point { x: 0.0, y: 5.0 })
    .arc_to((5.0, 5.0), 0.0, true, true, Point { x: 10.0, y: 5.0 })
    .arc_to((5.0, 5.0), 0.0, true, true, Point { x: 0.0, y: 5.0 })
    .close();
```

A mistake in the data is an `SvgPathError`, which implements `std::error::Error`, with the byte offset it starts at, so parse an icon once, when the application starts, and not each frame.

### Sizing it to text

A widget declares its size up front, so one that holds text needs to know how big that text is. `ui.measure_text(text, &style)` asks the measurer the layout uses, so the answer is the size the text will have, and `ui.text_style()` gives the theme's plain text to start from:

```rust
let style = ui.text_style();
let label = ui.measure_text("Save changes", &style);
let size = Size::new(label.width + 24.0, label.height + 12.0);
```

`ui.measure_text_wrapped(text, &style, width)` is the size when the text wraps at `width`. Shaping costs time, so measure once and keep the answer while the text stays the same, as with any work in a view. `examples/layout.rs` draws a badge this way.

### A named group

`Ui::named_group(name, style, |ui| ..)` is a column reported as one node with an accessible name, for a card or other group of text that says one thing; see [accessibility](accessibility.md#naming-things).

### A button with content

`Ui::button_with(Button::new("Edit").on_click(Msg::Edit), |ui| { ui.label("Edit"); ui.key_cap("F2"); })` is a button that shows what the closure declares instead of its text, which is its accessible name and is not drawn: `[Edit [F2]]`, `[F3] Filter`, or `Search ... Ctrl K`. `ui.key_cap(text)` (`UiWidgets`) is a small bordered cap in the label's ink, and it takes a `&Shortcut` too (`ui.key_cap(&shortcut)` shows it as `Ctrl+K`, as the user has bound it). The content is a row laid out by the button's own style (its `gap`, `justify_content` and padding), centred across, and as large as the content when the button's width and height are `Auto`; give a button a width and `Justify::SpaceBetween` and the last item sits at its far end. It combines with `Button::command`: `Button::new("").command(&search).style(..).on_click(..)` takes the label and the shortcut from the command, and the content is yours.

The button is one target: hover, press, click, touch, keyboard, focus ring and cursor are the button's, wherever in the content they land, and its hover, pressed and disabled colours reach the content that sets no ink of its own. What it holds is presentational: it is not focusable and not reported to assistive technology or found by `Harness::by_label` apart from the button, so `by_label("Edit")` finds the button alone. A widget that takes input (a button, a check box, a text field) inside it would never be reached, and is a misuse: a panic in a debug build, a `DiagnosticKind::Misuse` diagnostic in a release one. A popover or popup anchored to the button is not part of its content.

### A button that stays on

`Button::new("Week").selected(self.view == View::Week)` is a button that is on or off: one of a few choices, a filter, a row that can be picked. A screen reader reads it as pressed or not pressed, and a test finds it in `NodeSnapshot::selected`. A click only sends the button's message; the application changes what is selected. In the default style a selected button is drawn in the theme's accent. A style of its own is used as it is, so give the selected one a style that can be told from the others. This works for `Ui::button` and `Ui::button_with`, and a button of a command with `Command::checked` shows and tells that state. `examples/dates.rs` has two such choices.

### A button with an icon

`ui.button` takes a text. For a button with an icon beside the label, declare both in the content of `Ui::button_with`, as above. A button that paints itself is a widget of your own with `Role::Button`: it is then a button to the keyboard (Tab, Enter and Space), to a screen reader and to a click, and it is the size you give it. Measure the label to size it, draw the icon with any primitive (a `Quad`, an `Image`), and send the message with `WidgetBuilder::on_click`:

```rust
fn icon_button(ui: &mut Ui<'_, Msg>, key: &str, text: &str, message: Msg) {
    let style = ui.text_style();
    let label = ui.measure_text(text, &style);
    let size = Size::new(14.0 * 2.0 + ICON + GAP + label.width, 8.0 * 2.0 + label.height.max(ICON));
    let name = text.to_owned();
    ui.keyed(key, |ui| {
        ui.widget(
            Style::default(),
            WidgetBuilder::new(move |input: &WidgetInput| CustomWidget {
                size,
                semantics: Semantics {
                    role: Role::Button,
                    label: name.clone(),
                    focusable: true,
                    ..Semantics::default()
                },
                primitives: vec![/* the fill (lighter when `input.hovered`), the icon, the text */],
                ..CustomWidget::default()
            })
            .on_click(message),
        );
    });
}
```

`crates/glassmere-core/tests/icon_button.rs` is the whole thing, with tests that its width is its label's plus the room around it, that Enter and Space click it, and that a click reaches only it. Its size is known when it is declared, which is what `measure_text` is for: while it is being declared a widget can only read the size the last layout gave it (`WidgetInput::size`).

### Testing it

The same harness the built-in controls use, with no window:

```rust
let mut harness = Harness::app(Size::new(320.0, 240.0), Page { dial: Dial::new(0.5) });
harness.run();
harness.focus(harness.find(&["dial"]));
harness.press(Key::ArrowUp);
assert_eq!(harness.state().dial.value(), 0.55);
assert!(harness.snapshot_accessibility().contains("value=\"55%\""));
```

`examples/dial-widget` is a whole crate that does this from outside the framework: a rotary dial with its own state, input, painting, semantics and tests, depending on `glassmere` and nothing private to it.

## What a widget cannot do

- Contain other widgets. A leaf is a leaf; something that holds children is a component that declares them.
- Measure itself against the room it is given, except by reading last frame's `WidgetInput::size`.
- Hear a drag and drop, an IME composition or a touch gesture: `UiEvent` has no variant for them. A drop is delivered to a `drop_target`, and a gesture to a `gesture_area`.

## Compact fields

`number_input` and `autocomplete` are 44 tall by default. To fit a toolbar, give them a style of their own:

```rust
let compact = Style { height: Length::Px(28.0), padding: 4.0, ..Style::button() };
ui.number_input(
    "Count",
    count,
    NumberOptions::default()
        .field_style(compact.clone())
        .stepper_style(Style { width: Length::Px(20.0), ..compact.clone() }),
    on_count,
);
// A click on a stepper leaves the keyboard in the field.
// No buttons at all; the arrow keys and the wheel still step it.
NumberOptions::default().without_steppers();
// The autocomplete's field.
Autocomplete::new().style(compact);
```

The wheel steps a number field, a slider or the focused thumb of a range slider by one step a notch while it has the keyboard focus and the pointer is over it, and it keeps the wheel at the end of its range. Anywhere else the wheel scrolls what is under the pointer, so scrolling a page never changes a value in passing.
