# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html). Before 1.0 a breaking change raises the minor version; see [API stability](docs/api-stability.md).

## [Unreleased]

### Added

- `CalendarLook` for the days of a calendar: their size, gap and radius, the paint and the weight of the picked day, the colour of the band of a range and whether it joins the days or fills each on its own, the colour of the mark of today and a ring in place of its dot, the size of the weekday names and the height of their row, the size of the arrows, and whether the days of the months beside are shown. `Calendar`, `RangeCalendar` and `DatePicker` (its popup, and that of a `date_input`) take one with `look`; the default is the look they had.
- `range_calendar_month` is `range_calendar_with` on a month that the application keeps, as `calendar_month` is for one day: a range of a whole year can open on the current month, and a preset can bring its own.
- `Ui::zoomed` draws one container at a scale of its own, as `Effects::set_zoom` does for the window: text, spacing, images and hit areas, and the menus and tooltips opened inside.
- `Ui::scale_to_fit` with `ScaleToFit` draws a page made for one size as large as it fits, never above 1, and with `min_scale` it stops there and scrolls. `Rect::scaled`, `Path::scaled` and `Primitive::scaled` do it to what is painted.
- `NodeRef::focus_ring_shown` tells a widget that paints a focus ring of its own whether it is to show.

### Fixed

- `Style::accent_color` on a calendar colours the mark of today.
- A calendar rings the day under its cursor only while the keyboard is used, as other widgets do with their focus ring, and not after a click. The second ring around all its days is gone.
- A form field with an error keeps its outline while it has the focus and a `focus_ring` of `FocusRing::NONE`.
- Presses on a calendar that come faster than the frames all count: each one on an arrow of a `calendar_month` asks for a month further, and each day or range picked is sent, also when an arrow or another day is pressed right after it.
- A widget wider than the scroll area around it no longer scrolls sideways to its end when it gets the focus or is brought into view: its start stays in sight, as the top of one that is taller already did.
- What fades out with an `exit` effect keeps its place in the stack: a later sibling, one with a higher `z_index`, a popover or a dialog that covered it still does, also one that opens in the same frame. It was drawn over the whole window until it was gone.
- On Windows a window that closes fades out like any other window, instead of staying on screen blank for a moment.
- A new window that is larger than its screen, as a size in logical pixels can be on a scaled one, opens as large as the screen has room for, on Windows without the taskbar, instead of reaching past its edges. A window that opens maximized is restored to that size too. A window that cannot be resized keeps its size, and so does a remembered one that lies over several screens.

## [0.2.3] - 2026-12-26

The API only grows in this release, but a literal of `FocusScope`, `DialogOptions` or `PopoverOptions` that names every field needs the new ones or `..Default::default()`. These changes in behaviour need no edit to compile, but an application or its tests may notice them; the entries are under Changed and Fixed:

- No shortcut runs while a menu, context menu, drop-down list or date picker is open.
- A disabled button with a background of its own keeps it, half mixed with the grey.
- The scrim of a modal dialog fades with the effects of its panel.
- Arrow keys in a `FocusScope` with `arrows` may move to another widget than before where widths differ.
- On Windows with Direct3D 12, windows are presented through DirectComposition.

### Added

- `Label::cut(TextCut::Start)` cuts a line that does not fit at its start, as a file path wants: `…/src/main.rs`.
- `Ui::cut_text` cuts text an application paints itself to a width, at either end.
- `FocusScope::fields` for forms: Enter in a single-line field moves to the next field (Shift+Enter to the previous one), and Up and Down to the field above or below. A field with `on_submit` keeps Enter.
- `Ui::region` is a column that says whether the pointer is over it or the keyboard focus is in it, counting everything inside. `Ui::focus_from_keyboard` says whether the last input was the keyboard.
- `AreaBuilder::on_hover` sends a message when the pointer enters an event area and when it leaves, counting everything inside.
- `Ui::named_group` is a column that screen readers, snapshots and tests see as one node with a name, such as a metric card read as "Revenue: 12 EUR". `Label::presentational` draws a label and leaves it out of what is reported.
- `DialogOptions::bare` and `PopoverOptions::bare`, with a `bare` field on both: the panel takes its style exactly, so a padding or radius of 0 is 0, and it gets no background, edge or shadow of its own. A bare dialog draws no heading, and its title still names it for assistive technology.
- `PopoverOptions::placement` opens a popover above its anchor or beside it, level with its top edge and mirrored in a right-to-left window, instead of only below. It takes a `TooltipPlacement` and flips to the other side where there is no room.
- `range_calendar_with` and `RangePick` tell of the first pick of a period, and of it being dropped, so that an Apply button can wait for both ends.
- `WindowButtons::normal`, `hover`, `pressed`, `close_hover` and `close_pressed` colour the caption buttons of a window that draws its own frame.
- `CommandPalette::width`, `placeholder`, `footer` and `style` set the look of a command palette.
- `Ui::responsive_size` tells a view the height as well as the width it was given.
- `Checkbox::size` sets the side of a check box.

### Changed

- A disabled button with a background of its own keeps it, mixed half way with `control_disabled`, instead of turning into the grey of one without; a transparent background stays transparent. Where the disabled text colour cannot be seen on the result (under 3:1), the text is drawn in the theme's `window` or `text` colour. For the old look, add `.on_disabled(Paint::background(theme.control_disabled))` to the style.

### Fixed

- No shortcut runs while a menu, context menu, drop-down list or date picker is open: the keyboard is the popup's until it closes, and a key it has no use for does nothing, also to the text or list that a context menu is open over. The suggestions of a text field have only the keys they use, before any command bound to one, and typing and other shortcuts go on.
- A key pressed after a list lost its selection, or after Enter activated a row of a data grid, is sent after the message of an event area around the rows, in the order they heard it. In 0.2.2 the message of the rows went first, so that a held arrow key could jump back where the application turns a page.
- An arrow key in a `FocusScope` with `arrows` no longer passes over a wide widget to a narrow one further on: what counts sideways is the gap between the two, not the distance between their middles.
- `KeyCap` takes the `border_color` and `border` of its style: they were ignored, and a `border` drew a second line around the cap's own.
- The scrim of a modal dialog fades with the `enter` and `exit` effects of its panel, at their opacity, duration and easing, without taking their movement. It appeared and vanished at once.
- An SVG that uses a costly embedded SVG many times is refused in less than half the time.
- On Windows with Direct3D 12 a window's content no longer twitches while the window is resized. Windows stretched the last frame to the new size until the next one, so a sidebar or title bar of a fixed size changed its size for a moment. Windows are now presented through DirectComposition, which RenderDoc does not support: capture with `WGPU_BACKEND=vulkan`.

## [0.2.2] - 2026-12-25

The API only grows in this release. These changes in behaviour need no edit to compile, but an application or its tests may notice them; the entries are under Changed and Fixed:

- An SVG image reads no file or address it names, and one that would take minutes to convert is refused.
- Event areas, gesture areas and custom widgets hear the wheel and the pointer under the edges that resize a window, also under a title bar.
- A double click or double tap on a row of a list, tree or data grid sends `GridMsg::Activate` after its `Select`.
- An area or custom widget that is dragging hears a `UiEvent::PointerUp` when the window loses the focus or a modal dialog opens.
- A `Ui::memo` declares its content again for more of what it reads.
- A signal or memo leaves its `Store` with its last handle, and dropping `Tasks` cancels the jobs still running.
- A minimized window goes on running `App::update`.
- An open menu or drop-down list with more than 100 items declares only the rows in view.

### Added

- `UiEvent::DoubleClick`: event areas and custom widgets hear two quick clicks on one spot, and two quick taps of a finger. It follows the second release and the message of what was clicked.
- `Context::event_waits` tells a host that a key comes ahead of what the input before it leads to. The host runs the view first, and what has the keyboard then decides whether the key is text, a shortcut or a copy.
- `Button::selected` makes a button that stays on or off, such as one of a few choices, a filter or a row that can be picked. A screen reader reads it as pressed or not pressed, and in the default style it is drawn in the theme's accent.
- `Ui::popup_effects` gives the menus, submenus, drop-down lists and popovers declared in it an `Effect` to appear with and one to disappear with. Without it they come and go at once, as before.

### Changed

- A double click or double tap on a row of a list, a tree or a data grid sends `GridMsg::Activate` after its `GridMsg::Select`. Only Enter sent it. A grid cell that can be edited opens its editor, as before.
- An SVG image reads no file or address it names. An `image` element with a path was opened from disk, so a picture from someone else could show a local file, or make Windows reach for a network share. Pictures in `data:` URLs show as before, unless they are over the limits for raster images: such a picture was decoded whatever its size, and now draws nothing.
- A `Ui::memo` declares its content again for more of what it reads: the hover, focus or press of something in it, a menu or list that is open, whether it is enabled, the theme, language and shortcuts, and what the host says about the window. Content that follows scrolling or layout (a virtual list, tree or grid, a property grid, a text area or code editor, `Ui::responsive`) and content that calls `Ui::request_redraw` is declared every frame. Inside a memo a drop-down never opened, `ui.enabled(false)` disabled nothing, a list showed no rows after a scroll and a new theme left old colours. The window's size is still for the state to name.
- A signal or memo leaves its `Store` once its last handle is dropped. A store kept one entry for each value ever made, so an application that makes a signal for each row grew for as long as it ran. `Store::graph` lists the values that still have a handle, and the `inputs` of a `GraphNode` in the order the signals were made.
- A `Store` with many values takes time in proportion to them, not to their square: setting one signal that 100,000 memos read takes 61 ms and took 10 s.
- Jobs that are still running are cancelled when their `Tasks` is dropped. Their threads went on until the process ended.
- An event area or custom widget that is dragging when the window loses the focus, or when a modal dialog opens over it, hears a `UiEvent::PointerUp`. It went on dragging. Code that takes a `PointerUp` for a click should use `on_click`.
- Copy and cut with several carets and nothing selected take the line of each caret. Cut removed them all and put only one on the clipboard.
- Replace all takes linear time on a long line: 10,000 matches in one line took 12 s in a development build and take 70 ms.
- Changing the kind of many selected blocks in a rich editor takes linear time: 100,000 code blocks took 11 s in a development build and take 0.3 s.
- The header of a data grid with many columns is arranged in one pass: 6 µs a call for 1,000 columns, where it took 1.3 ms.
- Editors in dock tabs that are not shown take no time in a frame. With 50 tabs of 500 paragraphs each a frame of the kernel took 11 ms and takes 2 ms.
- An open menu or drop-down list with more than 100 items declares only the rows in view. With 8,000 items a frame took 20 ms, and the one that opens it 70 ms; both take 1 ms. A test or assistive technology finds those rows in the tree, each with its place among all of them (`NodeSnapshot::collection`).
- The view is declared once, no longer twice, when only the height of a side-by-side split changes, or only the width of a stacked one or of a virtual list that fills its parent.
- Input given to `EmbeddedUi::event` is handled by the next `update`, at the time of that update. It was timed by the one before, so two taps either side of a long sleep were a double click.
- The CPU renderer keeps at most about 16,000 glyph images. It kept one for each size and position a glyph was ever drawn at, so animated text made it grow without end.
- A window that is minimized (Windows) or not shown (Wayland) goes on running `App::update`, so jobs, timers, tray and menu commands and requests of assistive technology work. They waited until it was shown again, and a timer that was due kept a core busy.
- Shortcuts work on Cyrillic, Greek and other layouts whose keys type no Latin letters: there a key means the letter it has on a US keyboard.
- Ctrl+Shift+F10, Alt+Shift+F10 and F12 with a modifier reach the application's commands. Only Shift+F10 and F12 alone belong to the host.
- `glassmere-dev` rebuilds on Windows while the application runs: it starts a copy, `<name>-hot.exe`. Every rebuild failed with "Access is denied".

### Fixed

- A button of a command with `Command::checked` (`Ui::command_button`, `Button::command`) shows whether it is on and tells a screen reader. Only `Ui::tool_button` did. A custom widget with `Role::Button` tells its `Semantics::selected` on Windows, where it was left out.
- The buttons of a rich editor's toolbar have names, such as "Bold (Ctrl+B)" and "Heading 1", and say whether they are on. A screen reader read "B" and "H1", and only the colour showed the state.
- Decoding an SVG searches the system fonts for the fallback of a character once per process, not once for each text, and maps the font files instead of reading them. 500 labels with an emoji took 100 s on Windows.
- A context menu (`Ui::context_menu` or `Ui::command_context_menu`), a menu of `Ui::menu_bar` and their submenus are as wide as their longest item needs. They were 220 and 260 px wide whatever was in them, and the shortcut of a longer item was drawn over its label. A menu button keeps the width its application gives it.
- An event area in a window with its own title bar (`Ui::title_bar`, `Ui::app_bar` or `Ui::resize_frame`) hears the pointer and the wheel again. The frame that holds the resize edges lies over the whole window, and everything was taken to have happened on it.
- The GPU renderer draws a box with both round and square corners (`Style::radius_corners`) without a seam one pixel wide through its middle, which showed at some sizes.
- A shadow or a gradient on a dark page fades without visible bands. Such a page has only a dozen 8-bit levels for the fade, each many pixels wide; the GPU and the CPU renderer now dither the steps between them. A fade can differ by one level from pixel to pixel, which a test that compares exact colours inside one may notice.
- A custom widget in a title bar (`Ui::title_bar` or `Ui::app_bar`) stops hearing the pointer once a press on it moves the window. Where the platform sends no release after such a drag, the widget went on hearing every move until the next press.
- An event area hears the pointer and the wheel beside a dialog that is not modal and between toasts. The layer that only places them was taken for what the pointer was on.
- A window with its own title bar can be resized by its edges while a modal dialog is open, and a wheel turned on an edge reaches the event area or the canvas (`Ui::gesture_area`) there, not only the list in it.
- A title bar that the view draws (`Ui::title_bar`, `Ui::app_bar`) works while a modal dialog is open, as the system's does: it is not dimmed, it moves and maximizes the window, and its window buttons work. They did nothing, or closed the dialog.
- A press on such a title bar, on its window buttons or on an edge of the window leaves the keyboard with the field that has it. Typing went nowhere until the field was pressed again.
- A dialog, a title bar, a menu bar or a file (`Ui::image_file`, `Ui::watched_text`, `BackgroundImage::file`) declared in a `Ui::memo` stays. Each was dropped by the first frame that skipped the memo: the dialog closed, the system's title bar came back and an image was never loaded. The inspector lost a store observed in a memo (`Ui::observe`) the same way. Such a memo is now declared every frame.
- Dialogs and toasts lie over a widget at the top level of the view that has a `Style::z_index`.
- The GPU renderer draws a square gradient, and a square shadow without blur, with whole edges, as it does a square box. Two side by side had a line between them, a gradient that filled the window had a pale frame, and an inset shadow meant for one side showed faintly on the others.
- A stroked curve that turns back on itself has a round tip in every renderer. The GPU and the embedded one put the stroke's join there: with a mitre, a spike or a tip cut short.
- The GPU renderer ends a stroked curve, and each dash and dot along it, square to the curve and not to its last flattened piece. It draws the last side of an open path that ends where it began, which was missing, and leaves no hole where a stroke is wider than what it goes round.
- The GPU renderer draws a path that crosses itself without holes in it, wedges beside it or missing pixels, and without the wait: 200 lines through one point took 15 s and take 0.2 s. A stroke wider than its tightest curve covers the whole tip.
- The CPU renderer fills a stroke that is wider than a bend of its path. It left holes there, and in the middle of a small circle. It draws a curve that nearly stops to its end, which could be cut off, and a square cap no longer moves the edge of the curve beside it.
- The end of a long curve is as smooth as the rest of it on the GPU, with `lyon_geom` 1.0.20. An application with a lock file gets it with `cargo update -p lyon_geom`.
- A square corner next to a round one looks the same on every graphics API: the GPU renderer drew the pixel in it, or the one inside it, lighter or darker than the sides on some.
- Text with a paragraph separator, such as U+2029, before text that runs the other way no longer panics when it is measured.
- Rich text breaks into the lines plain text has. With a CRLF, text that is not all ASCII got an empty line too many, a lone CR did not break ASCII text, and a line break at the end added no line. In both, the carets after a line feed followed by a CRLF were a byte off.
- The caret of an empty line that is centred, aligned to the end or right to left stands where its text will start, not at the left.
- A space typed where a line wraps, or before a first word that fills its line, keeps the caret on its line. It jumped to the end of the text.
- A long word that runs against the direction of its paragraph, such as an address in a Hebrew sentence, is shown whole when it has to break. Its beginning was lost and a line stayed empty. Such a paragraph may now break between any two letters.
- Spaces past the width of a wrapped line do not count towards its measured width, so a label is no wider than the box it was wrapped to.
- A font family asked for in another case than the installed one (`inter` for Inter) is reported as missing. It was drawn in the default font without a word.
- No two damaged regions of a frame overlap. With more than eight, a part could be painted twice.
- A comment in the style sheet of an SVG no longer hides a chain of references from the depth limit, which could overflow the stack.
- The style sheets of an SVG are applied in time that the size of the file bounds: 10,000 rules on one line took 3.3 s and take 8 ms, and a file of 1 KB could take minutes. An SVG whose styles would still take seconds is an error.
- An SVG that would take more than about ten seconds to parse or to convert is an error. A few KB of `use`, masks, patterns or namespaces could keep the thread that loads images busy for hours.
- Animated PNG and WebP images are turned by their EXIF orientation and converted by their colour profile, as still ones are.
- `Ui::responsive` is told a new width without further input. It stayed at width 0, and after a resize at the width before, until the next event.
- A list, grid, split, text area or `Ui::responsive` part whose size changes and changes back within two frames, as one inside another responsive part does, is built for the size it has. It kept the one in between until the next input.
- A custom widget is built for the size layout gives it from the frame after it appears. It kept the size it was first built for until some input.
- A view that reads `Response::focused` is declared again when `Ui::request_focus` or `Effects::request_focus` moves the keyboard, and `Effects::request_focus` with a key that is in several places picks the first of them, not any. The focus it moves shows at once, not after the next input.
- A view that reads `Response::pressed` is declared again when a finger holds a button that sends a message, and when a press ends because its widget is disabled or a dialog covers it. The button did not look held, or went on looking held until the next input.
- A view that reads `Response::hovered` is declared again when layout moves a widget under a resting pointer or away from it, and when a context menu is asked for away from the pointer. It kept the old answer until the pointer moved.
- In an application whose `App::view_state` has not changed, picking the item a combo box already shows closes its list, a list opened by the tap that leaves a number field shows at once, and the arrows of a calendar turn its month.
- A slider or a field shows the application's value again when the application refused the new one, also under `Ui::memo` and with `App::view_state`.
- `Context::run` without an `App` keeps no events of event areas. The queue grew with every pointer move.
- The diagnostics no longer report changing keys for a virtual list that is being scrolled, for one whose new rows push the others out of view, or for a log that drops its oldest row for each new one, as the lists of the inspector do.
- The `Relayout` diagnostic says what ends it: a short text that changes every frame must not wrap. It advised a fixed size, which changes nothing.
- A press anywhere outside an open menu closes it, also on a text area, a rich editor, a scrollbar, a drag source or a dock tab.
- A list or menu closes when the widget it belongs to is hidden with `Style::hidden`. It was not drawn any more, and the arrow keys and Enter still picked from it.
- An open menu or list closes when the application or assistive technology moves the focus out of it, and when a modal dialog opens over it. It stayed open and kept taking the keys.
- A context menu asked for at another point while it is open moves there. It stayed where it was.
- A press on a row of an open list leaves the keyboard with the field. A click on a suggestion of an autocomplete field that lasted longer than a frame closed the list and picked nothing.
- A row of an open menu or list that assistive technology focuses is highlighted, and the arrows and Enter go on from it. The row took the focus away, and the list of an autocomplete field closed.
- Setting the text of an autocomplete field that does not have the focus, as assistive technology does, opens no list. One that was never shown took the keys of the widget that had the focus.
- The menu row that Enter picks is lit as soon as the pointer is on it, and stays lit when the pointer leaves the menu. It was not lit until something else ran the view.
- A finger that rests before it lifts does not fling, and taps on two widgets are not a double tap, also when the finger is lifted over the one tapped before.
- A pan, and the flick after it, moves what was under the finger when it went down. It moved whatever came to lie there: a list within the page that was panned, or the list of another dock tab.
- A finger lets go of a button or a drag source that the view disables. The button was clicked once it was enabled again.
- A finger that lifts or rests does not give the keyboard to a widget that was disabled or hidden under it. `Context::focused` named that widget, and a view that reads `Response::focused` went on showing it with the focus.
- A modal dialog that opens during a press or a drag ends it. A slider, a scrollbar, a dragged dock tab and a gesture area went on beneath the dialog, and a finger that was down tapped what the dialog showed under it.
- A finger that rests on a row selects it for the context menu that opens, and one that rests in a code or rich editor places the caret. The menu acted on the row that was selected before.
- Input that comes faster than the frames, as from a barcode scanner or while a frame takes long, goes to what the input before it leads to, as it does with a frame between them. What came after the Enter, a step or a step button of a field, a key that opens or leaves the editor of a grid cell, opens a submenu, opens or closes a calendar, picks a day, closes a dialog or the find bar, or a toolbar button of a rich editor went to what was there before or was lost, and so did an arrow after text with suggestions or commands for it and Down after Tab into a time field. A press into a field put the caret by the text from before what was just typed.
- Every command picked from a menu runs, also when several are picked within one frame, and before what is typed, clicked or tapped after it. Only the last one ran, and after them.
- Tab right after an arrow key in a tab strip goes into the panel. It went to the first widget of the window.
- What was typed in a field is sent at once when a dialog that the view opens takes the keyboard. It waited for the next input.
- A finger held outside a text field or an editor keeps scrolling it while it selects, as the mouse does.
- A double tap or a long press on the first half of a word selects that word, not the one before it.
- A gesture area hears that a contact or a pan taken away from it is over. Its response stayed active.
- A submenu no longer opens or closes after the pointer has left the window, and a menu whose owner is outside the window opens inside it.
- A submenu stays open when the wheel scrolls the menu beside it. The row that had been under the pointer took the menu 200 ms later, wherever it was by then.
- Tab goes on from a radio button that is not the chosen one. It went back to the start of the window.
- The buttons of a toast take it off the screen at once. It stayed there until the next input.
- Escape closes a popover that holds nothing to focus. Inside a dialog it closed the dialog.
- A popover that a modal dialog opens over is painted beneath the dialog and takes no clicks until it closes. It lay over the dialog and its scrim.
- A modal dialog declared in the content of a popover takes clicks. The press closed the popover, and the dialog went with it.
- A modal dialog has the keyboard from its first frame. A popover that opened with it, `Effects::request_focus` and the grid whose edit opened it took the keys beneath it; what asked for the focus has it once the dialog closes.
- A popover that opens beneath an open modal dialog, and a request for the focus there, leave alone what is typed in the dialog, its open list and a button held down with a key. The number was sent, the list closed and the click was lost.
- A modal dialog keeps the keyboard when the widget in it that has the focus is hidden, or is a list with nothing left to scroll. Nothing had it until the view ran again.
- What had the focus before a modal dialog has it again also when the dialog had nothing to focus, when the lower of two dialogs closes first, and when what took the focus meanwhile is gone. Nothing had the keyboard then.
- Assistive technology no longer reaches what a modal dialog covers: `Context::action` returns `false` for it. A window that gets the keyboard back while such a dialog is open no longer gives it to a field beneath the dialog.
- A dialog that floats above a modal one keeps the focus a press gives it, and the one it has when a modal one with nothing to focus opens beneath it. Its fields could not be typed in. Tab goes round all the dialogs above a modal one with nothing to focus, and what had the focus before has it again once they are closed.
- Tab and the other keys no longer reach what a disabled modal dialog covers.
- When several dialogs or windows close at once, the focus goes back to where the one that had it took it from, and what asked for the focus beneath two dialogs has it. It went where another one said, or nowhere.
- A popover that opens as a dialog closes gives the focus, when it closes in turn, to what had it before the dialog. Its anchor got it, or nothing did.
- When the tab that has the focus is closed, or the application does not show the tab an arrow key asks for, the tab that is shown has the focus. Nothing had the keyboard then.
- What an input method is composing leaves the screen when Tab leaves its field in an application whose `App::view_state` has not changed, and when a dialog with nothing to focus opens. It stayed in the field.
- A press whose release went to another window ends at the next press. A click after a held scrollbar only let go of the scrollbar, and a slider went on following the pointer after a click on a scrollbar.
- A finger that rests in a field sends the number typed in the field it left at once. It was sent when the finger lifted.
- A press ends with its release also when an event area begins to keep the pointer meanwhile. A slider, a scrollbar, a canvas that the mouse pans and a drag went on with the button up.
- A scrollbar that the pointer was on is thin again when a dialog opens over it or the content moves it away. It stayed wide until the pointer moved.
- A button held down with Space or Enter is clicked when the application asks for its focus again meanwhile. The click was lost.
- A step down from a slider's maximum that no step lands on goes to the last step: from 10 to 9 in steps of 3, not to 6. The two thumbs of a range slider at one end of its track can be dragged apart, and a wheel distance that is not a number moves nothing.
- The caption of a slider writes the value the slider shows: with the decimals of a step below 0.000001 or of a minimum finer than the step, without the rounding errors of its steps or a minus sign before zero, and without a colon when the slider has no label.
- The sliders of the colour picker stay where they are dragged. The hue jumped from 360 to 0, and dark colours lost their hue. A colour button without `alpha` shows and names its colour opaque, and the hex field reads `#rgba`.
- What was typed in a number, date, time or colour code field is sent before the press that leaves the field. A press that selected another row of a grid, or a tap in a list, wrote the number to that row. It is also sent when assistive technology presses a button in the toolbar of a rich editor; it was lost.
- A press on a slider of the colour picker keeps the hex code typed just before it. The two undid each other.
- Both ends of a range slider, and several sliders of a colour picker, can be set before the next frame, as assistive technology does. Only the last one counted.
- A calendar keeps the month on show when its selection is cleared, and a range calendar drops a range that was begun before the application gave another or its limits disabled the first day. Assistive technology hears which day is today, in the word a message file gives as `glassmere-calendar-today`.
- A date typed with digits of another script is refused. They cut the number short, so another day could be sent.
- A time picked from the list of a time field is sent whatever words the locale has for am and pm.
- A time field inside `Ui::memo` opens its list of times, and a time or date field there shows its value again when it is left. The list never opened, and text that is no time or date stayed.
- Enter in a time or autocomplete field whose list has nothing for what was typed leaves the list closed. The whole list opened right after.
- The style of a date field applies once and to the whole field. Its margin and border were drawn twice, and its direction and text colour did not reach the button.
- A combo box whose selection is out of range sends the last item when it is picked.
- A tooltip on a number field, or on a password field with a reveal button, shows over the field.
- A tooltip whose delay is `Duration::MAX` never shows. It panicked.
- A tooltip goes, or does not come, once its widget is moved, hidden or covered under a pointer that rests. It stayed until the pointer moved.
- A tooltip leaves nothing behind when it goes. Under a high-contrast theme, and with a border wider than its shadow reaches, its edge stayed on the window until something else was drawn there.
- Two command palettes in one view keep a query and a highlight each.
- A split view that is smaller than the minimums of its panes lowers them from its first frame, leaves room for its own padding and border, and grows with the window again. Its divider no longer jumps to the middle.
- A split inside `Ui::memo` lowers its panes' minimums when it gets less room, and raises them again. Its divider and second pane went out of view.
- A data grid scrolls to the cell that is edited, sends what was typed when the keyboard leaves the cell, sends a refused value once, and ends an edit that is scrolled out of view or whose row or column is gone. While a refused value waited in a row that a filter had taken away, no other cell could be edited.
- The editor of a grid cell that is left without a change closes at once, a refused value shows its reason at once, and the current cell is highlighted as soon as its editor closes and no longer once a dialog has the keyboard. All of it waited for the next input. Assistive technology reads the number that was typed last in such an editor, not the one before.
- A property grid that is scrolled keeps the rows of a group inside another.
- A number of a property grid whose objects have different values stays empty when its field is left unchanged, also in a `Ui::memo` and in an application with `App::view_state`. It showed the first object's number, as if all had it.
- A list, tree or grid that appears with a selection its model does not have reports that at once.
- A key pressed right after End, Home, Page Up or Page Down in a list, tree or grid, or after one that opens or closes a row, goes by the rows there are then. It went by those around the row that was selected before, or was lost. Expanding a tree row through assistive technology opens that row.
- Focusing or selecting something taller than its view shows its start.
- `text_matches` finds a Greek word whichever form of sigma is typed.
- A stored column width that is not a number is ignored. The grid panicked.
- Assistive technology can scroll a data grid sideways, and scroll what is disabled, as the wheel does. The rows of a grid report how far they are scrolled in their snapshots.
- Assistive technology that moves the focus from one row's button or field to the next gets through a whole list or tree. The list scrolled along without declaring further rows, so it ended a few rows below what was on screen.
- Assistive technology reads the lines of a rich text editor with the spaces and line breaks between them. The last word of a line and the first of the next were read as one.
- The code and rich editors scroll back to the caret after an edit that does not move it, such as Delete.
- A selection dragged past the edge of a code or rich editor scrolls it at the same speed at every frame rate. At 60 frames a second it went seven times too fast.
- In a code editor with lines wider than its box, a drag selects up to the pointer and stays there, and a press near the right edge selects nothing. Every move of the pointer selected a character or two more.
- A double click in a code or rich editor takes the word of the letter under the pointer. On the outer half of a word's first or last letter it could take the space or the word beside it.
- A code editor shapes its lines again at a new font size, declares all the lines a new height holds, keeps the caret in view when it is very narrow, and does not panic without a limit to its height. After Escape only the next Tab leaves it.
- Selections, matches and diagnostics stay on their text while an input method composes on the same line, and a press in a field that composes lands under the pointer.
- A pointer that moves after a double or triple click keeps the word or line that was selected, and a second quick click with Shift extends the selection. Both started a selection from another place.
- The caret follows a press to the other side of a direction boundary or past the end of a wrapped line, and the arrows collapse a selection to their side in right-to-left text.
- A text field keeps its caret when the application refuses an edit or takes it some frames later.
- Word movement, Home, double click and whole-word search keep a combining mark with its letter, and no edit leaves the caret inside a character it has formed, such as a flag.
- A paste of one character into a text field, text area or code editor is an undo step of its own, and so is typing after an undo. Undoing a delete in a rich editor brings back the caret, not a selection. Undo, redo, indenting and carets that merge keep the primary caret, which the view follows.
- Tab brings every caret on a line to a tab stop.
- A link follows only a press that began on it, once for a held Enter, and a link with a bold word in it is one link for the keyboard.
- Selecting a word or a block ends what was begun at the old caret. Bold could stay on, and typing joined the undo step of text elsewhere.
- Lines pasted into a rich editor all take the formatting at the caret, text typed over a selection goes where the selection was, and a selection from the end of a block is marked after its text, not over its first letter.
- A code block turned into another kind of block becomes a block for each line. It kept line breaks that Markdown could not save.
- Markdown keeps the underline of spaces at the ends of bold or italic text, and a link whose target has a backtick.
- Searching without case finds a final sigma, and Ctrl+D no longer joins matches that overlap.
- The find bar searches again when its editor shows another document. Replace all could replace whatever stood at the old places.
- A find bar that opens again has its last query selected, so typing replaces it. What was typed was added to the old query.
- A number that rounds to zero is written without a minus sign.
- A shadow that a style change removes or shrinks, the focus ring of a scroll area that moves or that no longer scrolls, and what an exit effect showed when reduced motion is turned on no longer stay on the screen of a host that repaints only what is damaged. Turning reduced motion off, and switching high contrast, repaints what it changes there.
- A widget that is transparent, moved, scaled or leaving keeps its shadow and its focus ring, and an exit effect that slides or zooms is no longer cut off at the place the widget had.
- A change inside a transparent widget more than twice as wide or high as the window, or past 8,192 pixels, leaves no edges of the last frame behind on such a host.
- A view that no longer scrolls lets go of the focus in the same frame. Its focus ring stayed for one more.
- A label bound to a text that changes from several lines to one that is too long ends in an ellipsis at its edge. It ran past its box, and a debug build panicked.
- The memory report counts every frame of an animated image.
- Taking a panel away before the selected tab of a dock no longer selects another tab.
- A dock move that would nest splits deeper than a saved layout may be is refused. The layout could not be loaded again.
- A dragged dock tab goes where the indicator says: an indicator wins over the edges and tab strips under it, a floating group hides what is behind it, and a tab let go on a divider floats. The drag ends when its panel or dock goes away, and on Escape before it has begun.
- The only panel of a detached dock window can no longer be moved into another new window.
- A saved dock layout shows no empty floating group for panels the application does not declare. A comment may follow a word in it without a space, and window ids above 4,294,967,295 are read on 32-bit targets.
- A tap on a divider or on the grip of a floating dock group, which moves nothing, sends no size or place.
- Every arrow key moves a floating dock group by its step, also when several arrive in one frame.
- A floating group that lies outside its dock, because the dock became smaller or the layout was saved in a larger window, is brought back into reach at once. In a dock with one tab group that waited for the next input.
- What is in a dock tab that is not shown takes no input. A finger that was down when the tab changed pressed a button there or gave it the keyboard, a held scrollbar went on scrolling it, and Ctrl+F could leave the keyboard in a search field out of sight.
- An event area around a dock hears the release of a press on a custom widget whose tab was hidden meanwhile. The widget no longer goes on hearing every move of the pointer once its tab is shown again.
- An animated image in a dock tab that is not shown no longer keeps the application drawing without a pause.
- A drop goes to the target under the pointer when it is let go, and to none outside the window. The last target that heard a move got it.
- Sliders, text fields and widgets that hold the pointer work inside a drag source. The drag took the pointer from them.
- A job that was cancelled or replaced after it had returned delivers nothing more.
- `Effects::set_binding` changes the shortcut in every window, also in ones that open later.
- `Effects::open_window` and `close_window` in one update open nothing. Toasts, dialogs and focus requests for a window that has closed are dropped; they had the host asked for frames for ever.
- `App::init` runs before `App::launched_again` when the application is started twice before its first frame.
- A channel is let go of when all its senders are dropped, and a job that has ended while others keep sending. Both were kept for as long as the application ran.
- In a style sheet `//` inside quotes or `url(...)` belongs to the value, `class card{` needs no space, and properties may follow the brace on its line.
- A class that extends another can put back `align-self`, `justify-self` and `aspect-ratio` with `auto`, and `transition` with `none`.
- A style number that is not finite counts as not set. The widget had no place and was not drawn.
- Lengths, shares and text sizes near the limit of `f32` are held to a bound that layout can add up. Such a box became infinite and was neither drawn nor hit.
- A step that is not finite and above zero snaps nothing, and a maximum that is not a number leaves a number field's range open.
- The GPU renderer draws text again after a frame with more glyphs than its atlas holds. Every later frame failed.
- The GPU renderer draws gradient stops that are out of order or out of range, and the colour past the last stop, as the CPU and embedded renderers do.
- A custom draw that is registered or removed shows on the next frame when only damage is drawn.
- The GPU renderer keeps a gradient thinner than a pixel and the whole mitre of a hairline, a dot on a stroke cuts no hole in it, and no dot is drawn where a dash pattern starts in a gap.
- A path that does not begin with a move starts at the origin and is drawn whole by every renderer. Parts of it were cut off, or missing in the embedded one.
- A path with a coordinate near the limit of `f32` draws nothing. A debug build panicked in the GPU renderer.
- The CPU renderer paints back everything that shares a pixel with what it repaints, so a frame drawn from damage is the same as a whole one. At a scale of 1.25 or 1.5 the edge of a neighbour could vanish, and round corners and turned layers could differ.
- The CPU renderer draws square gradients, shadows without blur and boxes with some square corners with whole edges. Two side by side had a line between them.
- The CPU renderer turns the square dots of a dotted line along the line, as the GPU renderer does, and draws nothing for a line that ends within the gap its dashes start with. The dots stood upright, and such a line was solid.
- In a window over 8,192 pixels the CPU renderer draws a transparent widget as large as the window sharp. It drew it at a lower resolution.
- A gradient stop that is not a number no longer blanks a gradient, and an image drawn from a rectangle far outside it no longer panics, in the CPU and embedded renderers.
- The CPU renderer skips text placed far off the surface and glyphs over 4,096 physical pixels. A development build panicked, and drawing an enormous glyph did not come to an end.
- Embedded: the damage of a frame stays on the screen, and the first frame lists the screen once.
- Embedded: what a box that shrinks, grows or turns leaves behind is cleared. The renderer draws such a box where it is, and only its transformed place was repainted.
- Embedded: a line that turns back on itself has its round join, and a line without length its round or square caps.
- Embedded: spaces past the width of a wrapped line do not count towards its measured width, and characters that show nothing (a byte order mark, direction marks, a soft hyphen, a zero width space) are not drawn as boxes.
- Embedded: a `Framebuffer` larger than a 32-bit address space is refused, not taken for a small one.
- `bdf_convert` reports a bitmap row or a glyph box it cannot use instead of panicking, and a very wide box takes it no longer than its rows.
- Holding the keys of a command no longer repeats them to the widget with the focus. Ctrl+D bound to a command also selected more in a code editor.
- Assistive technology can no longer end the application with a character index out of range, no longer waits on a very long line of an editor (100,000 characters took 2.6 s for each update in a development build), and redraws the window when it scrolls it sideways.
- What was typed in a number, date or time field of one window is sent before a press in another window. The press could select another row first, and the number was written to that row.
- A screen reader is told which row of a context menu the arrow keys are on. For it the focus stayed on the widget that had it before the menu opened.
- A focus that assistive technology is not told of, such as that of a widget inside a button, no longer ends the application while a screen reader is in use.
- Assistive technology that first asks for a window while it is minimized gets its content. It found the window empty until it was shown again.
- A screen reader is told the right place of a list row, a tab and a tree row. The first of three tabs was number 2 of 0, the first row of a list number 2, and the top of a tree level 2. The rows of a menu and of a drop-down list have a place as well.
- On Windows a screen reader is told which day of a calendar is selected. A button named by its tooltip is no longer described by the same words again, and a place kept free with an empty label is no text to read.
- The header of a property grid's group is named by the group alone and says whether it is open, and assistive technology can open and close it. It was a button called "▾  Layout".
- A window opened and closed in one update stays closed, and closing a window closes the dialogs of its dialogs too.
- A window behind a modal dialog takes no actions from assistive technology, no drops from other windows and no presses on its caption buttons.
- A window maximized from its title bar goes back to the size and place it had. The maximized ones were saved in their stead.
- Pasting an empty text leaves the selection alone, and a copy with private bytes but no text pastes back until something else is copied.
- A view can watch the file its window's style sheet comes from. It never got the content.
- Dragging a file out of a window no longer panics for a file on a network share, a path over 260 characters or an empty list. The drag stays in the window.
- A graphics card with small texture limits is used. The window fell back to the CPU renderer.
- A file dialog on Windows opens in a folder given as a relative path or with forward slashes.
- An & in a command or submenu shows in the native menus and the tray menu.
- An application with a tray icon no longer grows with every movement of the mouse over it. One that uses the `tray-icon` crate itself gets no events for Glassmere's icon.
- An empty `app_id` registers no name for notifications, and a window state that could not be saved leaves no temporary file.
- `glassmere-dev` says when a path given with `--watch` does not exist.
- Markup: `bind` inside a loop or a component writes to the value it reads. It wrote to a value of the same name at the top, so the widget did not change.
- Markup: style properties apply in the order they are written, `{values}` among them, and of a property written twice the last counts for events and bindings too.
- Markup: `fit: cover` needs no quotes, a `spacer` keeps `grow: 0`, a selection of -1 chooses no radio button, a `data` block may open its brace on the next line, and a `\` before a CRLF joins the lines as before a line feed.
- Markup: what has no effect, such as a class on a component or an image `fit` that does not exist, is reported in `Context::style_warnings`.
- Markup: errors on the first line of a file with a byte order mark name the right column.
- Designer: an edit keeps line breaks, tabs, comments and a byte order mark, does not overwrite a save it has not shown, and refuses a value that would not be read back. A property written twice no longer panics the inspector, a space can be typed at the end of a field, and two elements written on one line can be moved past each other.
- Designer: `--style` without a file is an error.
- `#[derive(Properties)]` compiles in a crate that denies missing docs, for field types made by a macro and for fields such as `self_`. `tr!` takes an argument named `type`, any expression for `ui`, and a manifest with comments or single quotes.
- Numbers written in any of the digits a locale can ask for with `-u-nu-` are read back, a large number keeps its decimals, and `1e+3` is read.
- A highlighter starts over when its editor shows a document with an earlier revision. It kept the colours of the other document.
- A message file that ends in half an escape is an error. The Fluent parser panicked and ended the application.
- `assert_snapshot` reports a stored snapshot it cannot read. It took it for a missing one and wrote over it.
- The inspector shows the grid of a widget that sets only `auto_columns` or `auto_rows`, and gives no average GPU time before one has arrived.
- The inspector can be read on a light desktop. Its window follows the system's theme, but its hints, its changed rows and the events that were handled were in colours made for a dark one.
- The details of a node in the inspector scroll. A node with a long text or many style fields had lines below the window's edge, and its "Focus in inspected window" button with them, that could not be reached.
- The inspector's GPU tab scrolls. With a dozen layers, each a pass of its own, or in a lower window its last lines were below the window's edge.
- Style warnings no longer push the end of the inspector's lists, and the newest event with it, out of the window. More than two lines of them scroll.
- The layers of the inspector's Scene tab are there in a low, narrow window as well, where the lines about the memory took all the room.
- Examples: text and lines can be read under the light theme, small windows reach the whole page, and buttons with nothing to do are disabled. In `ide` the file in use follows the tab that shows, in `panes` the tabs, file buttons and word wrap work, `grid` keeps its sort when a filter changes, "Keep a backup copy" in `dialogs` has a setting of its own and "Wrap long lines" in `docking` wraps.
- The `dial-widget` example turns the way the built-in slider does, takes the wheel only while it has the focus, and refuses a value that is not a number.
- A file dialog on Windows (`Effects::choose_files`) fills its list at once also when it opens over a window that is about to be repainted, as during an animation. That repaint was asked for again and again while the dialog was open, so the timers the dialog loads by were hardly ever served: its list stayed empty and it took a whole core. The dialog now has a thread of its own; the window it belongs to is still drawn while it is open, and other windows can be used.

## [0.2.1] - 2026-12-20

The API only grows in this release. These changes in behaviour need no edit to compile, but an application or its tests may notice them; the entries are under Changed:

- A time, date or colour hex field sends `on_change` on Enter, when it loses focus or on a pick, not for every prefix typed.
- Text that does not fit ends in an ellipsis unless its style says `TextOverflow::Clip`, which was the default.
- A check box, radio button or switch is 4 px wider, and text in a control taller than its line is centred.
- On Unix, SIGINT, SIGTERM and SIGHUP run `App::exiting` and end with status 0.
- Accessible names no longer have the shortcut in them.
- The tree, layout and accessibility snapshots of `glassmere-testing` have no `$space` line for a tree row, and a command palette row is at `item-N/pick`.

### Added

- `Button::command` makes a button the button of a `Command` and keeps the style it was given: the command's label, enabled state and shortcut, and a menu pick of it, work as on `Ui::command_button`, which is now this with the default style.
- `Ui::button_with` is a button that shows what a closure declares, laid out as a row by the button's own style and drawn in its colours, and `UiWidgets::key_cap` is a small bordered cap for a key, so a button can read `Edit [F2]`, `[F3] Filter` or `Search ... Ctrl K`. The button is one target and one named node to the pointer, the keyboard and assistive technology; a widget that takes input inside it is a misuse. `examples/ide.rs` has them.
- `Style::radius_corners` gives each corner a radius of its own (`Corners::top(8.0)` for a header on a rounded card), and a stylesheet takes `radius: 8 8 0 0` and `radius-top-left` and the like. The scene has `Primitive::RoundedQuad` and `Path::rounded_rect_corners`, and the CPU, wgpu and embedded renderers draw them; where the four radii are equal the kernel still sends a `Quad`.
- `Ui::range_calendar` with `RangeCalendar` and `DateRange` picks a range of days over one or more months (`months(2)`) with one pair of buttons; the first pick sets one end, the second sends the ordered `DateRange`, Escape drops the first, and the days between are drawn on a band. See `examples/dates.rs`.
- `Ui::calendar_month` is `Ui::calendar` with the month shown owned by the application: the buttons and keys send `on_month`, so several calendars can turn together.
- `glassmere_win32::show_filled` shows a window already filled with a colour.
- `Style::accent_color` (stylesheet `accent-color`) sets the colour of a check box, radio button, switch, slider, range slider, progress bar, spinner, or the bar of a selected row of a list, tree or grid, in place of the theme's `accent`; `Color::TRANSPARENT` draws no bar. A check box tick or switch knob is drawn in the `text` colour when the `window` colour would not show on the accent.
- `Context::set_misuse_panics` chooses whether a misuse of the API panics or is reported as a `DiagnosticKind::Misuse` diagnostic, so a test can check either outcome whichever way it was built.
- `GraphicsBackend::Adaptive` in `GraphicsOptions::backend` starts desktop windows on the CPU renderer and gets a graphics device only once one is needed: at the first frame for an application that set `AppOptions::gpu`, otherwise after six of the last twelve frames take the CPU renderer over 4 ms (less on a display faster than 100 Hz). The device is made off the event loop's thread, every window moves to it, and none moves back. The minimal app then shows its first frame after about 60 ms instead of 500, holds 10 MiB private instead of 54 and is not woken while idle. `AppOptions::gpu` is then called when the device is made rather than when the window opens. The default stays `Auto`.
- `glassmere_render_wgpu::Pipelines` with `Renderer::with_pipelines`, which compile a renderer's pipelines on another thread.
- `GridModel::column_align` aligns a column's text, `End` for a number, in its header, body and footer alike, and `GridModel::cell_style` gives a body cell a text colour, a background and an alignment of its own through the new `CellStyle`. A colour that cannot be read on the cell is moved toward white or black until it can, and the selection and the cursor show through a background. A model that gives `ListModel::row_revision` must change a row's number when its styles change. The data grid example right-aligns its numbers and colours negative ones.
- `ListModel::row_revision` lets a model say when a row changed. With `Some`, `virtual_list`, `tree_view` and `data_grid` leave a row they already show as it is until that number changes, or the row's index, its selection, the cell cursor, an edit, the columns or the theme does; `None`, the default, declares every row on every frame as before. `TreeModel` answers it for its rows. With it, scrolling a 1,000,000-row table ten rows a frame takes 23% fewer instructions, moving the cell cursor 61% and selecting a row 40%; scrolling a 100,000-node tree takes 16% fewer.
- The `dialogs` example has a command palette.
- `Harness::press_with` presses a key with modifiers, and `Harness::press_shortcut` presses a `Shortcut`, which can be a character such as Ctrl+S.
- `NodeSnapshot::labelled_by` is the label a form field shows for its control.
- `MenuButton` with `Ui::menu_with` and `Ui::command_menu_with` gives the button of a menu a style and its popup a width; `Ui::menu` and `Ui::command_menu` keep the 220 px button.
- `GestureBuilder::mouse_pans` lets the mouse pan a gesture area: a drag with the primary button, and the wheel (Shift for sideways).
- `Image::smooth(false)` draws an enlarged image as sharp blocks, the same on the CPU, wgpu and embedded renderers.
- `NodeSnapshot::shortcut` is the shortcut written beside a menu item, a command palette row or a command button.
- `Effects::request_focus` takes the key of a container: the focus goes to the text of an editor, else to the first widget inside that Tab reaches.
- `tools/linux-check` has scripts that check the examples on a Linux machine with a real GPU.

### Changed

- `examples/ide.rs` has a Find, Replace and theme command with a shortcut in its toolbar, and shows the shortcuts in key caps: its accessibility snapshot and its toolbar look differ.
- A program made from the template has a release profile that makes it much smaller: a minimal Windows program is 10.0 MB instead of 15.0 MB, and a Linux one 12.9 MB instead of 27.0 MB ([performance](docs/performance.md#footprint)). The link takes longer. An existing program gets it by copying `[profile.release]` and `[profile.release.package]` from `templates/app/Cargo.toml`.
- `TextOverflow::default()` is `Ellipsis`, as in `Style::default()`; it was `Clip`.

- A time or date field (`time_input`, `date_input`) sends `on_change` when you press Enter, leave the field or pick from its list, no longer for every prefix you type. Typing `25:99` used to commit 2:00, and `2026-02-30` a day in February; now text that is not a valid time or date sends nothing and reverts. A valid one is rewritten in the locale's form.
- The check box, radio button and switch have 6 px of padding instead of 4, so the focus ring leaves room between itself and the label. A toggle is 4 px wider.
- A frame without a declaration, such as a hover or a caret blink, no longer cuts every one-line label to its width and prepares every editor again: only a label or editor whose box, text or style changed is prepared. An idle frame of a 300-row form takes 99% fewer instructions.
- A row of a list, tree or grid that a scroll only moved keeps its paint. What is in a row is painted from the row's corner and moved to its place as the scene is put together, so the scene is the same either way. Scrolling a table takes 9% fewer instructions and a tree 8%, and with `ListModel::row_revision` 32% and 25% fewer than before both changes (0.56 to 0.37 ms and 0.19 to 0.14 ms a frame on a Ryzen 9 3900X). A scroll area of other widgets takes 2 to 3% more.
- A grid whose model gives `ListModel::row_revision` and whose handler captures nothing keeps its header while its columns, their labels and the sort stay; the handler must then make its message from its argument alone. A frame finds commands with shortcuts, caption buttons and event areas in one walk of the nodes, and a rectangle inside the region damaged last is not added to the damage. With these and the two changes above, scrolling a table with `ListModel::row_revision` takes 52% fewer instructions and a tree 29% fewer (14% and 11% with a model that gives none).
- A wheel scroll places only what is inside the scrolled area, and the bounds walk costs less per node: scrolling a pane beside 1,000 other widgets takes 51% fewer instructions, scrolling a 300-row form 9%.
- Removing a node no longer hashes its id for four per-node tables that are nearly always empty.
- A declaration of more than 512 containers no longer allocates its element vectors again every frame: each container keeps the vector its children were declared in. A 10,000-widget form allocates 0.43 MB a frame instead of 23.6 MB, and holds up to 13 MB more between frames.
- A container a declaration creates takes the child vector of a node the frame before removed, so a table or tree that shows other rows each frame no longer grows a new vector for each: a table jumping to a random row allocates 0.58 MB a frame instead of 1.2 MB and declares 5% faster.
- A node painted for the first time paints into the chunk a removed node left, so a table that shows other rows each frame no longer allocates a chunk, its primitives and its text for each: a table jumping to a random row makes 3,355 allocations and 0.25 MB a frame instead of 4,049 and 0.58 MB, and paints in 86 µs instead of 121, and 186 in its first 600 frames on Windows.
- A widget declared again with the style it had no longer copies that style into its node, and a node is 176 bytes smaller: a form declared again as it was takes about 7% fewer instructions, and a 10,000-widget form holds 2.9 MB less.
- A widget declared again as it was allocates less: a scope of more than eight widgets reuses its key table, reconciling a container no longer copies its child list, an unchanged text input keeps its value and placeholder strings, a check box reuses its box, and a switch, radio button or collapsible header keeps one copy of its label. An unchanged form row makes 6 allocations instead of 9.
- `TreeModel::set_expanded` works out only the rows under the item it opens or closes, not the visible order of the whole tree: collapsing a branch of a 100,000-node tree takes 94% fewer instructions.
- A node keeps whether its text is one line, found when the text is set and only if it differs from the one it had, and the search tests sixteen bytes at a time. Every walk over the nodes used to look through every text for a line break one character after the other: a window of 40 wrapped paragraphs dragged narrower and wider takes 36% fewer instructions a frame, a form of 300 rows declared again 4%.
- `MonospaceMeasurer` measures a line of ASCII that does not wrap by its length, without splitting it into graphemes: a table jumping to a random row in a headless run takes 7% fewer instructions.
- A container makes the table of its children's keys when a child is first looked up by key, not whenever its children change, and a widget declared where it was last frame is found by its place: a table jumping to a random row takes 5% fewer instructions, and a form declared again 3% fewer.
- A line with `TextOverflow::Ellipsis` that layout measured to fit is not measured a second time to find that out: a table jumping to a random row takes 4% fewer instructions, with shaped text too, and two allocations fewer for every cell.
- A container that is new or removed costs less: its children are named to the layout engine from one list that is kept, the children of a new one are not looked up among old children it does not have, and a removed one is searched for exit effects without a copy of each list of children. A table jumping to a random row takes 2% fewer instructions and 350 fewer allocations a frame.
- The layout node of a removed node is kept, up to 1,024 of them, and given to a node made later instead of being dropped and made again: a table jumping to a random row takes 4.5% fewer instructions.
- A frame that declares a view again leaves a one-line label alone when no declaration changed it and its box is as wide as it was, where it worked out the room of every label and compared its text and style: a form of 300 rows declared again behind `Ui::memo` takes 11% fewer instructions. A label whose text changed is not measured again for its ellipsis when layout's measurement shows that it fits: a form whose 300 rows all change text takes 13% fewer.
- The cells of a data grid's body rows are put where the column widths say, without asking the layout engine about each: a table jumping to a random row takes 28% fewer instructions and about 490 µs instead of 660, one scrolling a row at a time 11% fewer. A right-to-left grid, rows lower than 12 px and the row being edited are laid out as before.
- The rows and cells of a list, tree or data grid write the names of their keys into the strings the keys let go of the frame before held, and allocate for none: a table jumping to a random row takes 1.6% fewer instructions and 348 fewer allocations a frame, one scrolling a row at a time 2% and 302.
- A row `tree_view` builds stands in from the left by the margin of its label, or of the row that holds its picture, where it had a spacer before it: a node less to make, lay out and remove for each row, with the same scene, hit testing and bounds. A tree scrolling ten rows a frame takes 15% fewer instructions and about 96 µs instead of 117. A row read from right to left and a row of `tree_view_with` keep the spacer. The row's `$space` node is gone from `Context::snapshots` and from the tree, layout and accessibility snapshots of `glassmere-testing`, which have a line less for each such row; the paths of the other nodes are as they were.
- The rows of a command palette are a list that declares only the rows in view: each is 40 px high with no gap and square corners, the highlighted one is filled with the theme's selection colour, and a window under 670 px high shows fewer than twelve. A row is at `item-N/pick`, not `matchN`, in a node path.
- A button, combo box, menu button, tab or single-line text field taller than its line puts the line in the middle, with a field's caret, selection and IME rectangle; it stayed at the top. `Style::align_content` `Start` or `End` still places it at the top or bottom, and a label, link or text area stays at the top. A 44 px field with 10 px padding drops its text 0.8 px (0 or 1 device pixels), which a test that reads a control's text rectangle sees.
- The hex field of `color_picker` and of a property grid's colour row sends a colour when you press Enter or leave the field, no longer for every prefix you type: typing `#ff00zz` used to commit yellow. A colour is rewritten in full (`#08f` as `#0088ff`), and text that is not one sends nothing and reverts.
- A `date_input` or `time_input` whose text is refused on Enter keeps it while it has the focus, outlined in the error colour and described as an error, and reverts when you leave.
- On Unix an application ends cleanly on SIGINT, SIGTERM and SIGHUP: `App::exiting` runs, the windows and the tray icon go, and the exit status is 0 instead of 130, 143 or 129. `close_requested` is not asked, and a second signal ends the process at once. This adds the dependency `signal-hook` on Unix.
- A style without a `text_overflow` ends text that does not fit in an ellipsis, and one line of text is held to its container, where it ran past it or was cut inside a letter. `TextOverflow::Clip` cuts it as before.
- A menu opened with the pointer starts with no row highlighted; one opened with the keyboard highlights its first row.
- Rows of a list, tree or grid have a hover colour, and sliders, splitters and dividers look different when hovered and when pressed. The wheel steps a focused slider under the pointer.
- Page Up, Page Down, Home and End move the focus in a focus scope with `arrows`, where they scrolled the view away from the focused row.
- The accessible name of a menu item, palette row or command button is its text without the shortcut, and the popup of a combo box or menu is named by the control that opens it. A test that finds one by a name with the shortcut in it needs the text alone.
- `tree_view` starts the name of a file where a folder's mark starts, not after a blank one.
- The items of `Ui::status_bar` wrap onto a second line in a narrow window.

### Fixed

- `Harness::by_label` and `query_label` find the control of a `form_field` by the field's label: the label no longer makes the name ambiguous.
- `Harness::press` and `press_shift` offer the key as a shortcut before they deliver it, as a window does, so a command bound to the key runs under a test; the key down goes to the focused widget only if no command took it.
- On Windows a window no longer flashes white as it opens on the CPU renderer, and one without the system's frame no longer flashes black in a light theme.
- A data grid with `Auto` or `grow` width shows its columns again after it had no rows; it stayed empty for good.
- A widget that holds a popover or a popup keeps the size it has without it. A custom widget or an image collapsed to nothing while a popover was open on it (and what followed moved), and a check box, radio button or switch lost its `min_height`, a wrapped label its lines, and a label or button its explicit width or `min_width`.
- A default field (`text_input`, password field with a reveal button, `combo_box`, `autocomplete`, `date_input`, `date_picker`) is never wider than its parent, so it fits a `PopoverOptions::default()` panel: `date_input` stuck out 24 px. A field a view gives its own `width` keeps it.
- Where focus returns when several dock panels with popovers leave a layout at once is the same every run; it was random, and focus was sometimes lost. Grid filters whose delays pass together and the contacts of a touch screen are handled in the order of their ids too.
- Focus is no longer lost when several popovers or dialogs go at once and the first of them would return it into another; it goes to the next one's target. Animated images that change frame together are repainted in the same order every run.
- The tick of a check box or radio button and the knob of a switch can be seen on any accent: they were the `window` colour, which is lost on an accent close to it. The four built-in themes look as they did.
- On Windows the first window honours the show command its launcher passes: a shortcut set to run minimized or maximized, `start /min`, or a launcher asking for `SW_SHOWNOACTIVATE` opens it minimized, maximized or without taking the foreground. The host used to show every window activated. `glassmere_win32::startup_show_command` reads the command.
- Switching `Style::unclipped` on its own updates clips and hit testing in the same frame, not at the next layout.
- A window drawn by the CPU renderer asks for its next animation frame one refresh interval after the last one started, not at once. On Windows, macOS and X11 presenting a CPU frame does not wait for the display, so an animating window redrew in a loop at about 75 % of a core.
- A GPU surface that wgpu refuses to configure, at start or on a resize, falls back to the CPU renderer (for that window) instead of panicking on the first frame. A native Wayland compositor that rejects the buffer afterwards still closes the connection; `docs/limitations.md` says to set `GLASSMERE_RENDERER=cpu` there.
- A notification posted with `platform::notify` is handed to a thread of its own. With a notification service that never answers, the window froze for the 25 s D-Bus timeout on every post.
- A tray whose icon is built again with the same pixels is no longer reinstalled by every view run, and an installed tray changes only the tooltip, icon or menu that differ. A StatusNotifierItem used to get a new `Id` each time.
- Escape closes a tab's panel menu opened with Shift+F10 or Enter on the strip's ▾ button at once, and focus returns to the tab. The "Panel options" tooltip no longer shows over an open menu.
- Replace all in a code editor leaves one caret after the last replacement, not one per match, so typing afterwards no longer inserts at every replaced place.
- Text on the code span and code block fills of the rich text and the rich editor, on the property grid's group headers and on a failed image's box meets 4.5:1 in every theme (7:1 in the high-contrast ones). Dark `theme.track` is lighter since 0.2.0, and text on it had fallen to 3.3:1.
- The focus ring of an accent button (a "Delete" button) shows: where the fill is less than 3:1 from the ring colour, the ring has a 2 px gap in the window colour inside it.
- The find bar keeps its height while you step through matches: the counter reserves the width of its longest form in the locale, and the replace field and buttons wrap with the search field, so the bar takes two lines where it took three.
- The value column of a property grid keeps 230 px and the name column 80 px at both ends of the divider, so a number field no longer shrinks to a sliver with its steppers off the window. A name wider than its column ends in an ellipsis.
- Comments and other syntax colours stay at 4.5:1 on the current-line band, the selection, find matches and bracket marks of a code editor. The current find match has an accent outline over the selection, so it is distinct in an editor that does not have focus.
- An SVG whose patterns, masks, clip paths, filters or markers refer to each other in a chain deeper than 32, or that hides deep nesting in an SVG image data URL, is an `ImageError::TooLarge` error instead of a stack overflow that aborts the process.
- An image over the side or byte limit reports `ImageError::TooLarge` instead of `ImageError::Decode`.
- Markup nested to the 64-level limit is shown on a 1 MiB stack in an unoptimised build (`Ui::group`, tabs and collapsible take less stack per level). A show counts the levels through the components it uses too, and what is deeper than 64 is left out and reported in `Context::style_warnings` instead of overflowing the stack.
- A reactive memo whose computation panics can be read again after the panic is caught, instead of reporting a false cycle.
- Turning reduced motion on ends a running style transition at once, and a keyframe animation with `Repeat::Forever` holds its last keyframe.
- `RichDocument::from_markdown` reads a lone `\r` as a line break.
- `DockLayout::apply` no longer reports a change for a `Ratio` that leaves the stored share as it was (shares are kept between 0.05 and 0.95).
- A `NumberOptions` with more than 100 `decimals` (markup `decimals: 1 / 0` reads as `usize::MAX`) panicked while formatting; at most 100 digits are shown.
- The designer's Add property (and `edit::set_property`) ran the new property into one on the line of the opening brace (`column { padding: 12`), and the edit was refused as a parse error; it is now written before it.
- Hot restart reads back the whole state from a state file with Windows line ends; the state started one byte early.
- The inspector's Scene tab no longer runs past the bottom of the window when the scene has layers.
- `UPDATE_SNAPSHOTS=0`, `false` or an empty value no longer rewrites snapshot references.
- Examples: the `richtext` editors copy and cut to the clipboard (`apply_with`, not `apply`); a cancelled Save as in `platform` no longer counts as saved; `localization` has room for its find bar, and a few labels in `animations`, `controls`, `layout`, `memo`, `paths`, `embedded` and `ide` read correctly.
- The query field of `Ui::command_palette` is as wide as the rows below it, not 280 px, and narrows with a window under 560 px.
- `Ui::command_palette`: Up and Down move a highlight over the commands that can be picked while the query field keeps the keyboard, Enter picks the highlighted one, and the list scrolls through every match. It showed the first twelve, Enter picked the first, and the arrows did nothing.
- A list, tree or data grid that starts with a selected row shows it in the first frame, and the first scroll after that is no longer undone.
- An SVG nested over 32 elements deep is an `ImageError::TooLarge` error; 100,000 nested elements overflowed the stack and aborted the process.
- `TextDocument::is_modified` is false again when undo returns to the saved text.
- A dialog is never wider than its window, and a split view whose minimum sizes do not fit lowers them in proportion instead of pushing the second pane out.
- A window destroyed from outside on X11 (`xdotool windowclose`) closes instead of panicking.
- A tray icon on Linux has a title: the window's, or the tooltip.
- On Wayland a window whose frame is turned off, as with a custom title bar, keeps the size it asked for; KWin made it 36 px taller.
- The GPU renderer anti-aliases a path whose edges cross, such as a star drawn as one outline, and two lines that cross in one stroked path.
- The CPU renderer no longer repaints the window when it wakes and the scene did not change: the idle `embedded` example used 54% of a core on Linux and uses 2%.
- The caption buttons of a custom title bar are drawn as paths; on Linux they were characters of a font that was not there.
- Docking: the drop indicators show above floating panels, a click on a divider no longer moves it, and the panel menu is as wide as its labels.
- Data grid: a header that does not sort no longer looks disabled, and resetting the columns brings back the application's frozen columns. A click on the stepper of a number field keeps the focus in the field, and a scroll thumb is at least 32 px long.
- A drop target is outlined along its rounded corners, and the source of a drag is dimmed while it is dragged.
- The focus ring of a scroll area goes around it, not over its content, and the owner of a native modal window drops its hover when the modal opens.
- A disabled text field, text area or number field is reported read-only to assistive technology.
- The find bar says "1 result", not "1 results", in English and German.
- The inspector's tabs scroll when they do not fit, and a long diagnostic title ends in an ellipsis.
- Examples: their pages scroll and wrap in a small window.

## [0.2.0] - 2026-12-11

An entry marked (breaking) needs an edit in code that compiled against 0.1.9, and [MIGRATION.md](MIGRATION.md) has the edit. A new field of a struct that is built with `..Default::default()` is not marked in its Added entry: it breaks only a struct literal that names every field, and section 2 of MIGRATION.md lists the fields 0.2 adds. What changed without a compile error is in its section 7.

### Added

- Assistive technology gets the right control type for links and progress indicators, and their states. `Role::Link` and `Role::ProgressBar` are new (`Role` is `#[non_exhaustive]`): `Ui::link` is a link, no longer a button, and `Ui::progress` and `Ui::spinner` are progress bars, no longer statuses; a role that is pressed now includes `Link`. `Semantics::read_only` (a text area, code editor or rich editor that is read-only) and `Semantics::busy` (a spinner, or a progress bar with no value) are new and are passed on as AccessKit's read-only and busy states, so a widget of your own can set them. A `Semantics` written out in full needs `..Semantics::default()`. Tests that look a link up as `Role::Button` or a progress bar as `Role::Status`, and stored `snapshot_accessibility` text with `Status` lines, need the new role. `examples/controls.rs` paints a link of its own. See [accessibility](docs/accessibility.md) and [limitations](docs/limitations.md).
- Pointer events carry the keyboard modifiers and the mouse button. `Modifiers` (`control`, `alt`, `shift`, `super_key`) is a field of `Event::PointerMoved`, `PointerDown`, `PointerUp` and `Scroll` and of the `UiEvent`s with the same names, and `PointerButton` (`Primary`, `Secondary`, `Middle`, `Back`, `Forward`, `Other(n)`; `#[non_exhaustive]`) is a field of a press and a release, so a handler can tell Ctrl and click from a click and a middle click from a left one without tracking keys itself. The winit host fills them in, and sends the secondary, middle, Back and Forward buttons as presses and releases that reach event areas and widgets of your own; nothing else acts on them, and `Event::ContextMenu` still follows the secondary release. `Event::pointer_moved`, `pointer_down`, `pointer_up` and `scroll` build the events for the primary button with no modifier, and `Harness::click_with(id, button, modifiers)` clicks with others in a test. `examples/dial-widget` resets on Ctrl and click.
- `Key::F(n)`, a function key by its number, and the winit host sends F1 to F24 as it. F2 is one too: `Key::F2` is a constant for `Key::F(2)`, and a grid still starts editing on it. A command's shortcut can be one (`ShortcutKey::Named(Key::F(5))`), and an event area or a widget of your own hears it as `UiEvent::Key`. A number outside 1 to 24 names no key. Three uses of the name stop compiling or change meaning (breaking): `use glassmere::Key::F2;`, `Key::F2` matched against a `&Key`, and a bare `F2` pattern after `use glassmere::Key::*;`, which now binds every key; see section 18 of [MIGRATION.md](MIGRATION.md).
- `Shortcut` implements `Display`, with the text `Shortcut::describe` gives, so a label can be built from a shortcut (`format!("Details   {shortcut}")`), and a function key in it reads `F5`, not `F(5)`. `examples/application` opens its details window with F4.
- High contrast. `Theme::high_contrast()` and `Theme::high_contrast_light()` are themes with near-pure colours, text at 7:1 and focus ring, selection and control boundaries at 3:1, which the tests check. The winit host shows `Theme::high_contrast()`, or `Theme::high_contrast_light()` when the system's contrast theme is a light one, in place of the application's theme while the system's high-contrast setting is on: read on Windows (`SPI_GETHIGHCONTRAST`, and the window colour for light or dark, `glassmere_win32::high_contrast_is_light`, in `glassmere-win32`) and, on Linux and the BSDs, from `gsettings` (`high-contrast`, and `color-scheme` for light or dark, light unless `prefer-dark`); macOS is not read. An installed stylesheet's tokens still apply. `follow_system_high_contrast(false)` or `GLASSMERE_SYSTEM_CONTRAST=off` turns it off; while it is shown, `Effects::set_theme` and `AppOptions::background` have no effect. `Context::high_contrast`, `Context::set_high_contrast` and `PaintCx::high_contrast` tell a harness or a widget; while it is on, buttons and fields with no `border-color` get a 2 px edge. See "High contrast" in [accessibility](docs/accessibility.md#high-contrast), [limitations](docs/limitations.md) and `examples/theming.rs`.
- A selected row of a list, tree or grid has a 2 px `accent` bar 3 px in from its start edge, clear of the focus ring, and the selected tab of the default tab look a 3 px `accent` underline, so that a selection shows at 3:1 in all four built-in themes; the `selection` fill alone was 1.1:1 against the other rows in the light theme, and the selected tab's surface 1.1:1 against the window. Both are painted inside the box, so no size changes, and a hovered or current row and a strip given a `TabStyle` have none. The bar is over the row's content: a row of your own should start its content 6 px or more from the edge, and a text field or cell editor in the row that has the keyboard and covers the bar has none while it has it (a button there does not hide it). The F12 inspector's Nodes, Events and Frames rows are 28 px tall, up from 22 or 24, for that. `Theme::contrast_issues` also holds `accent` to 3:1 against `selection`, `row` and `row-alternate`, which a custom theme can fail, and so can one `token accent` for both themes. Scene snapshots of a selected row or tab have one more quad. See "Theme" in [styling](docs/styling.md#theme).
- The find bar (captions, options and result counts), the rich editor's toolbar tooltips, the dock's panel menu, the drag actions read by assistive technology and the default names of lists, editors and property grids are built-in messages (`glassmere-find-*`, `glassmere-replace*`, `glassmere-rich-*`, `glassmere-dock-*`, `glassmere-drag-*`, `glassmere-list-items`, `glassmere-editor`, `glassmere-rich-editor`, `glassmere-properties`) with Czech and German translations, where they were English only. The English is unchanged. See "Localization" in [text](docs/text.md).
- [Extending the framework](docs/extending.md): the files to change, in order, to add a widget, a style property, a renderer primitive, a platform request or a message string, and short records of why the code is built as it is.
- [Writing a host](docs/hosts.md): the turn a host runs and what it answers. [Architecture](docs/architecture.md) gains "Threads, panics and failures" and "Kernel invariants", and [extending](docs/extending.md) "Adding a host" and "Adding a role or an action".
- The guide gains [Shipping](book/src/shipping.md) and [Troubleshooting](book/src/troubleshooting.md), and [performance](docs/performance.md) a section on the frame budget.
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
- `Slider` and `UiWidgets::slider_with`: a slider with a style of your own, `Slider::new("Volume").style(..)`, in place of the fixed 280 by 64 pixels. `ui.slider` is `slider_with` with the default style.
- `ColorPicker::style`: a style for the picker's column, in place of its width of 280 and gap of 8. A pixel width also sets the width of the popover of `color_button`.
- The stylesheet reference is public: the `StyleSheet` documentation lists every property `parse` and `Style::set_property` accept, and a test keeps it in step with the parser.
- `Harness::settle` runs batches until every job and channel value has reached `update` and nothing animates: it blocks on a wake-up the driver sends, up to ten seconds, and animates on the harness clock, so a test no longer sleeps in a loop. `Harness::advance(by)` moves that clock and runs a batch. `Harness::bounds(id)` and `Harness::center(id)` give a node's rectangle and the point `click` uses. `AppDriver::pending_tasks` counts the jobs and channel values not yet delivered, which `settle` waits on. See `Harness::settle` and `crates/glassmere/tests/docs_crate_example.rs`.
- `Harness::find`, `by_label`, `hover`, `click`, `click_with` and `assert_snapshot` are `#[track_caller]`, so a failed lookup or comparison points at the line of the test, not at the harness. The panic of `assert_snapshot` for a directory or file it cannot write names the path.
- `glassmere_scene::MAX_GRADIENT_STOPS`: the most stops of a gradient a renderer keeps (8), for a renderer of your own. `glassmere_render_cpu::MAX_GRADIENT_STOPS` and `glassmere_render_wgpu::MAX_GRADIENT_STOPS` are re-exports of it, and the embedded renderer drops the same stops.
- `Command::shortcut`, `Command::enabled` and `Command::while_editing`, builders for the fields that had none, so a command is built without struct update or a positional `None`. The `application` and `ide` examples use them.
- `TreeModel::expand_many(ids)`: opens a saved set of rows and works the visible rows out once, where `set_expanded` for each does it every time (k open rows cost k passes over the tree). The `ide` example uses it.
- `Theme::is_dark()`: whether a theme is dark, by the luma of its `window`, for what has to follow the theme and is not a token (a syntax highlighter's colours). The window's menu bar and the `editor`, `ide`, `dashboard` and `richtext` examples use it.
- `GraphicsOptions::power_preference` (`GpuPowerPreference::LowPower`, the default, or `HighPerformance`) chooses the adapter on a machine with more than one, and `GraphicsOptions::present_mode` (`GpuPresentMode::Fifo`, the default, `Mailbox` or `Immediate`) chooses when a frame is shown. Both were fixed at the low-power adapter and vertical sync. A program that builds `GraphicsOptions` without `..Default::default()` needs the two fields.
- `Semantics::placeholder` is the hint of an empty text field, and a text field's `placeholder` is passed to assistive technology through it (AccessKit's placeholder property). A custom widget can set it too. A program that builds a `Semantics` literal without `..Semantics::default()` needs the field.
- `Context::base_theme`, the design tokens before a style sheet's are applied. The desktop host keeps it while it shows a high-contrast theme, so the theme it puts back no longer carries the sheet's colours as its own.
- New hooks on the hidden `WidgetKind`, each with a default: `name` (what the inspector and the harness's text dumps call a `Kind::Widget` node), `background` (what fills its box in the state it is in), `flags` (with the new `WidgetFlags`: `TEXT_LEAF`, `TAKES_VALUE`, `SWITCH` and `HANDLE`) and `lead` (the room before its text). A widget states through them what the kernel read from its `Kind`. See [MIGRATION.md](MIGRATION.md), section 17.
- `Style::toggle()` is the style a check box, a radio button and a switch take by default: a padding of 4 and a minimum height of 44, with the content centred.

### Changed

- `InspectorModel::export_path` (a `String` that began with `failed: ` on failure) is `InspectorModel::export`, an `Option<ExportStatus>` with `Written(PathBuf)` and `Failed(String)`, and `InspectorModel::nodes` is read through `InspectorModel::nodes()` (breaking; see MIGRATION.md, section 13).
- `Harness::snapshot_accessibility` prints more of what a node has: `live=`, `description="..."`, `orientation=`, `collection=index/total` (with `level=`, `column=`, `columns=` and `sort=`), `drag=` and `selection=anchor..cursor` after the number, and ` [modal]`, ` [invalid]` and ` [required]` after ` [focused]` and ` [disabled]`. A snapshot file of that text that holds a toast, a form field, a splitter, a grid, a tree, a drag source, a text selection or a dialog changes: regenerate it with `UPDATE_SNAPSHOTS=1` and read the diff. [API stability](docs/api-stability.md) now says which text may grow.
- `Event::PointerMoved`, `PointerDown`, `PointerUp` and `Scroll`, and `UiEvent::PointerMoved`, `PointerDown`, `PointerUp` and `Scroll`, are struct variants with the new `modifiers` and `button` fields (breaking); `UiEvent`'s pointer variants name their `position`. `Event::PointerDownWithShift` is gone, as `PointerDown` with `modifiers.shift`. A handler that acted on `UiEvent::PointerDown` or `PointerUp` now also hears a middle or secondary press, so it names `button: PointerButton::Primary`. See [MIGRATION.md](MIGRATION.md), section 12.
- A press of the primary button with Alt held adds a caret in a code editor in the context, from `Event::PointerDown`'s `modifiers.alt`, where the winit host sent `Event::Editor(EditorCommand::AddCursorAt)` instead of the press. Over anything else the press is no longer lost: a button, a field or an event area gets it as it does any press, with `alt` in its modifiers. See [MIGRATION.md](MIGRATION.md), section 7.
- `Event::KeyDown` has a `modifiers: Modifiers` where it had `shift: bool`, so a key press carries Ctrl, Alt and the super key as well as Shift (breaking), and the winit host sends all four. `UiEvent::Key` has a `modifiers: Modifiers` where it had `shift: bool` too (breaking), so an event area or a widget of your own hears them on a key as it does on a pointer event. See [MIGRATION.md](MIGRATION.md), section 16.
- The `label` of `VirtualListOptions`, `PropertyGridOptions`, `CodeEditorOptions` and `RichEditorOptions` is empty in their `Default`, which means the built-in (translated) name, so a program that read the default label sees an empty string. The rich editor's toolbar buttons are keyed by their message key (`$block-glassmere-rich-heading-1`), not by the English tooltip (`$block-Heading 1`).
- A stylesheet's `shadow: x y blur ...` reads `blur` as CSS's `box-shadow` does, as the blur radius, which is twice the standard deviation `Shadow::blur` holds. A value copied from CSS now looks as it does in a browser; one written for 0.1.9 draws twice as sharp, so double it to keep the old look.
- A slider's and a range slider's caption shows as many decimals as the step has: "Volume: 50" for a step of 1 and "Opacity: 0.35" for 0.05, where it always showed two ("Volume: 50.00"). The accessible value is unchanged.
- The self-contained built-in widgets move into a crate of their own, `glassmere-widgets` (breaking). They are now methods of the `UiWidgets` trait, which `glassmere` re-exports: add `use glassmere::UiWidgets;` (or import `glassmere::*`) where a view calls them. This release moves `Ui::switch`, `Ui::radio`, `Ui::radio_with`, `Ui::progress`, `Ui::spinner`, `Ui::collapsible`, `Ui::checkbox`, `Ui::checkbox_with`, `Ui::slider`, `Ui::range_slider`, `Ui::color_picker`, `Ui::color_button`, `Ui::calendar`, `Ui::date_picker`, `Ui::date_input` and `Ui::time_input`, with `Switch`, `Radio`, `Progress`, `Spinner`, `Collapsible`, `Checkbox`, `RangeSlider`, `ColorPicker`, `DEFAULT_SWATCHES`, `Calendar`, `DatePicker` and `TimeInput`. Lists, the data grid, the text editors, tabs, split panes, the dock and the property grid, which run on engines of the core, stay methods of `Ui` itself; `glassmere::Switch` and the other paths through the facade are unchanged, and code that depends on `glassmere-core` alone adds `glassmere-widgets`. The crate builds without `std`, as the kernel does. `glassmere_core::kernel` is the hidden interface the widgets are built on; it is not a stable API. See [architecture](docs/architecture.md) and [MIGRATION.md](MIGRATION.md), section 10.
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
- The default features are `desktop`, `derive` and `images` (breaking). `syntax`, `fluent` and `regex` are no longer on by default, because only some applications use them: one with no code editor compiled a syntax highlighter and its grammars. An application that uses `glassmere::syntax`, `glassmere::fluent` or regular expressions in the code editor's find bar names them, as in `glassmere = { version = "0.2", features = ["syntax", "fluent", "regex"] }`. Without `syntax` or `fluent` the module is not there, and the compiler's error names the feature; without `regex` the application compiles, and a search that asks for a regular expression finds nothing and says in `FindState::error` that the feature is off. With the defaults the crate now depends on 297 crates on Linux, 209 on Windows and 200 on macOS, where it depended on 332, 248 and 238. What that saves is building them, about a tenth of the processor time of a clean build. A release binary is the size it was, because the linker already left out what the application did not call ([footprint](docs/performance.md#footprint)). A later release can put a feature back among the defaults without breaking anyone, and cannot take one out. See section 9 of [MIGRATION.md](MIGRATION.md).
- `AppOptions::devtools` is on by default in a debug build only. It was on in every build, so a released application opened the inspector on F12 or with `GLASSMERE_INSPECT` set, and kept its last 256 input events for the Events tab, typed text among them. A release build now does neither unless the application sets `devtools: true`, which is how to read the frame times of one; `false` still leaves the inspector out of a debug build. A debug build is one with debug assertions, which Cargo's `dev` profile has. The examples `ide`, `reactive` and `application` turn the inspector on, and the `cargo generate` template leaves it to the default.
- The minimum supported Rust version is 1.92 (breaking), up from 1.90, because muda 0.22, rfd 0.18 and tray-icon 0.27 need it. taffy is 0.16. See "Start here" in [MIGRATION.md](MIGRATION.md).
- `Style::transition`, `layout_transition`, `enter`, `exit`, `animation` and `background_image` are `Option<Box<_>>` (breaking), as `gradient` and `shadow` are, so a node that sets none of them carries a pointer for each: `Style` is 552 bytes, down from 768 in 0.1.9, and building, moving and comparing one for every node of a frame is faster. The setters (`Style::transition(..)` and the like) and the stylesheet are unchanged; code that assigns the fields wraps the value in `Box::new`. See [MIGRATION.md](MIGRATION.md), section 4.
- `Style::default()` keeps its 12 px `gap` and its `shrink` of 0. The notes of 0.1.9 said that changing them waited for this release. They stay as they are: every row and column of every application is laid out with them, and other values would move them all without a compile error. `Style::web()` has the flex defaults of CSS (`gap` 0, `shrink` 1 and stretching `align_items`) for a container that should behave as one does there; see [Coming from the web](docs/from-the-web.md).
- `Stroke` is no longer `Copy` (breaking), because its dash pattern is a `Vec`. `Primitive::Path`'s `fill` is an `Option<Fill>`, which holds a brush and a fill rule; `Some(color.into())` gives a solid fill. See [MIGRATION.md](MIGRATION.md), section 5.
- A gradient whose start and end are the same point paints its last stop on the GPU as well as on the CPU. The GPU used to paint the first stop.
- wgpu 30 (breaking). It is part of the public API through `AppOptions::gpu`, `CustomDraw` and the renderer, so an application that draws with wgpu itself needs wgpu 30 too. See "Start here" in [MIGRATION.md](MIGRATION.md).
- Most public enums are `#[non_exhaustive]` (breaking), so a later release can add a variant without breaking a `match`; a `match` on one needs a `_` arm. The closed sets that stay exhaustive are listed in [API stability](docs/api-stability.md#what-a-release-can-add). See [MIGRATION.md](MIGRATION.md), section 1.
- Structs the framework fills in and the application only reads are `#[non_exhaustive]` and cannot be built outside their crate (breaking). Among them are `FrameStats`, `MemoryReport`, `NodeSnapshot`, `NodeDetails`, `CollectionInfo`, `FrameDiagnostic`, `GraphNode`, `DragInfo`, `GestureResponse`, `RichEditorResponse`, `ResolvedText`, `Swipe`, `Pen`, `WidgetInput`, `RenderStats`, `CpuStats`, `CustomDraw`, the GPU profile and memory types, the devtools records, and the error types `DockLayoutError`, `StyleSheetError` and `FluentError`. See [MIGRATION.md](MIGRATION.md), section 3.
- Options structs are built with `..Default::default()`, so they can gain fields without breaking an application. A struct literal that names every field stops compiling (breaking): the fields 0.2 adds to `AppOptions`, `Theme`, `Command`, `MenuItem`, `Tab`, `TreeItem` and the other structs built that way are in [MIGRATION.md](MIGRATION.md), section 2. `Stroke` and `DialogOptions` now implement `Default`.
- A widget that takes no typed text shows its focus ring after the keyboard and not after a click or a touch, as a browser does. A field you type into still always shows it, and so does a window before the first press. A press hides the ring and the next key that does something shows it again. Code that checked for the ring in a scene after a click, as a snapshot test might, sees none: focus the widget with `Tab` or `Action::Focus` first.
- Over a scroll area the winit host showed a hand, because a scroll container was focusable by kind; it shows the arrow. A button with `Style::focusable(false)` keeps its hand.
- A scroll container is focusable only while it scrolls. One that fits its content, as a pane that is only there for layout, no longer takes focus from a click on it or on empty space or a spacer inside it, and Tab no longer stops on it. A click there leaves focus where it was, or clears it, as a click on a plain container does. A container that overflows still takes focus, so that the arrow keys, Page Up and Page Down scroll the one you clicked. It was focusable whatever it held; code that focused an empty scroll view with `Action::Focus` now finds the action refused.
- A widget of your own with the role `Checkbox`, `Radio`, `Tab`, `MenuButton`, `MenuItem` or `Option` is pressed like one with `Button`: a click, Enter and Space activate it. It was announced as what it said but reached by neither. A widget with one of these roles that handles Enter and Space itself through `on_event` now hears `UiEvent::Key` and then `UiEvent::Activate` for each press, where it heard only the key; one that toggles on both toggles twice, so handle one of them, or move to `on_click`, which is sent once. Its `PointerDown` and `PointerUp` are unchanged.
- A frame that declares nothing no longer builds a text style for each text field: a field is prepared against the style it was last shaped with until the next declaration, which is the only time a node's style changes. An idle frame of 300 fields is about 15% faster than in 0.1.8.
- A frame that declares nothing no longer copies the blocks of each rich editor: 20 blocks cost 64 allocations a frame, and 200 blocks 607.
- The light theme's `accent`, `focus` and `thumb` are darker (`#0f766e`, was `#0d9488`), so they can be told from what they lie on.
- CI runs the kernel's tests in a release build, the GPU tests on a software Vulkan adapter (not required yet) and `cargo publish --workspace --dry-run`, which caught the dev-dependency of `glassmere-core` that closed a cycle with `glassmere-widgets` and is gone from its published manifest. [docs/releasing.md](docs/releasing.md) describes how a release is made.
- The clippy lint table is stricter: `must_use` on pure results, no `let _ =` on a `#[must_use]` value, no printing from library code, `# Errors` and `# Panics` sections, a reason on every `#[allow]`, and a 100-line limit per function (`clippy.toml`). Behaviour is unchanged; `#[must_use]` is added to many public functions, which `crates/glassmere/tests/api.rs` records. [CONTRIBUTING.md](CONTRIBUTING.md#lints) lists the rest.
- Every public fallible function returns an error type of its crate that implements `std::error::Error` and is `Send + Sync + 'static`, instead of a `String` or a `Box<dyn Error>` (breaking). `run` and `run_with` return `RunError` (also `glassmere::RunError`), so a `main` that returns `Box<dyn Error>` writes `run(..)?; Ok(())`; `Renderer::render` and `render_cached` return `RenderError`; `glassmere::image::decode`, `load` and `Loader::finished` return `ImageError`; `IcuFormat::new` returns `IcuError`; and `Style::set_property`, `TextDocument::find_all_regex` and `GridModel::set_cell` return `CoreError`. The enums are `#[non_exhaustive]`, a variant that wraps an error returns it from `Error::source`, and `Display` keeps the text of 0.1, except that `RunError` and `RenderError` lead with where the failure came from. `Context::set_image_file` and `set_watched_file` still take the failure as text. See [MIGRATION.md](MIGRATION.md), section 11.
- `MarkupError` and `SvgPathError` are `#[non_exhaustive]` (breaking: a struct literal or a pattern without `..` outside their crate no longer compiles), `SvgPathError` implements `core::error::Error` without `std`, and `ModelError`'s message says what is wrong instead of printing the variant.
- The desktop host's problem reports (a stylesheet or watched file that did not reload, an image that did not load, a graphics fall back, a diagnostic) are `tracing` warnings on the `glassmere` target when a subscriber collects them, and go to standard error only when none does; they went to standard error always, where an application with a log never saw them.
- A copy, cut or paste the system clipboard refuses logs a `tracing` warning, as a copy of an image or of text from an editor already did.
- `FontFamily::Named` holds an `Arc<str>`, not a `String` (breaking), so that the family of the theme or of a style is shared, not copied, each time an element is declared and its text properties are resolved, which allocated for every element with a named family. `FontFamily::Named("Inter".into())` compiles as before; a name built from a `String` needs `.into()`, and one read back is an `Arc<str>`. See [MIGRATION.md](MIGRATION.md).
- `Renderer::render_cached` takes one `RenderFrame` instead of nine arguments (breaking). `RenderFrame::new(device, queue, target, physical_size, scale, scene, clear)` is what `Renderer::render` takes, and its fields `scene_changed` (the old `bool`, `true` unless set) and `damage` (empty unless set) are set after it. `RenderFrame` is `#[non_exhaustive]`, so a later release can add a field without another break. `render` keeps its signature. See [MIGRATION.md](MIGRATION.md).
- `Button::default()` and `Link::default()` are enabled, like `Button::new("")` and `Link::new("")`. They were disabled, so a button built from `Default::default()` did not answer until `.enabled(true)`.
- The hidden `glassmere_core::kernel` (breaking for a widget built on it): `Kind::Progress`, `Spinner`, `Checkbox`, `Calendar`, `Switch`, `Radio`, `Disclosure` and `DockHandle` are gone. The progress bar, the spinner, the check box, the switch, the radio button, the header of a collapsible section, the grid of a calendar, the split pane's divider and the dock's handles declare `Kind::Widget` and say what the variants said through `WidgetKind`, with `role` and `focus_stop` and the new `name`, `background`, `flags` and `lead`; `Kind::Divider` names only the data grid's column sizer. A `Kind::Widget` whose role is pressed is activated like a button, by a click and the `Activate` action and, when it is a Tab stop, by Enter and Space; one whose role is `Radio` joins the radio set of its parent. A key reaches the `key` hook of every focused `Kind::Widget`, and `Expand` and `Collapse` click one whose `expanded` is set and whose role is pressed. A section header's arrow keys and hover fill are its own `key` and `background` hooks. The Rust type of the widget is part of its node's identity, so two types under one key are two nodes. Nothing changes for an application. See [MIGRATION.md](MIGRATION.md), section 17.
- A check box, a radio button and a switch sit 4 px from the edge of their box, not 12, so that one lines up with a button above or beside it, and keep the 44 px height of a finger: their default style is `Style::toggle()`, where it was `Style::button()`. A slider's track runs 10 px in from either side of its box, where it ran 12, so that it starts where its caption does; its halo is as large as it was and stops at the box's edge at either end. A style of your own is unchanged. See [MIGRATION.md](MIGRATION.md), section 7.

### Removed

Everything under this heading is breaking. [MIGRATION.md](MIGRATION.md), sections 5 and 6, has the replacement for each.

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

- Closing a dialog after a dialog opened from it has closed returns focus to the button that opened the first one; it went to the window.
- `Recorder::event` keeps at most 300 characters of an event's description, ending in an ellipsis when it cut some, so that a large paste is not stored whole for every event the inspector records.
- The harness's text snapshots (`snapshot_tree`, `snapshot_layout`, `snapshot_accessibility`) indent a node by its depth in the tree, not by the number of `/` in its path, so a node whose key contains a `/` (a tab named after a file, `src/main.rs`) and everything below it is no longer indented one level too deep. A stored snapshot of such a tree changes: regenerate it with `UPDATE_SNAPSHOTS=1`.
- The `counter`, `images`, `workbench`, `gestures`, `application`, `ide` and `dashboard` examples painted their panels, captions and level colours from the dark palette, so under the light theme they were hard to read. They read the theme's tokens now (the dashboard's two series colours are fixed, 3:1 on both surfaces). The IDE example colours only errors as text, because the light theme's `warning` is 3.2:1 on white, short of the 4.5:1 words need. The docking example shows the error when it cannot save its layout instead of dropping it.
- A window or screen larger than the device's largest texture (several screens or a high scale factor can reach 8,192 pixels along a side) made wgpu panic when the surface was configured. The device is asked for the adapter's largest texture, up to 16,384 pixels, and the desktop host sizes the surface to the window up to `max_texture_dimension_2d` and renders at that size.
- A lost graphics device (a driver reset, a removed GPU, a changed remote session) left a dead window or a panic, and a lost surface was recreated again and again. Every window is woken when a device is lost, so that an idle one does not stay dead. The window now makes a new device and surface once, and is painted by the CPU renderer, as at start, when that fails or they are lost before a frame is shown. wgpu errors that cannot be returned are reported and no longer panic. `GpuSetup` runs again on the new renderer. See "Plugging one in" in [renderers](docs/renderers.md).
- The light theme's `track` was 1.4:1 against the window, so an off switch, the groove of a slider or progress bar, a field's border and a divider were hard to see. It is `#808fa5` now, 3.1:1. `Theme::contrast_issues` also checks the `track` and the `thumb` on the window and surfaces (3:1), which it did not look at. The accent fill on the groove is about 1.7:1 in the light theme as a result, as both cannot be 3:1. A disabled slider, range slider or progress bar has the control's colour for its groove, so that its value is still the darker part.
- The data grid paints a refused edit in the theme's `danger` with the window's colour for the text, where it was a dark red literal under the theme's text, 1.8:1 in the light theme. A single-line editor's caret is in the colour of its text, where it was always the theme's `text`. Text selected in the refused cell is below 4.5:1.
- Image decoding is bounded. A 68-byte PNG that declared 2^20 by 2^20 pixels aborted the process, and one whose header made the pixel count overflow panicked. A file is now at most 256 MiB, a raster image at most 16384 pixels along a side and 256 MiB decoded, an SVG file at most 16 MiB (a vector image rasterizes within the same side and byte limits), and a file over a limit is an `Err`. A decoder that panics on a damaged file, such as `usvg` on an SVG filter with a huge `order`, is an `Err` for that file as well, where it ended the loader thread and left every later image loading forever. See [limitations](docs/limitations.md).
- Drop-down lists, menus, popovers, tooltips and dialogs cast a shadow and have a 1 px edge in `popup_border`, and drop-down lists and menus are rounded, with rounded highlights. They were flat, so a white menu or tooltip in the light theme had no visible edge, and a popover over a dialog blended into it. A style's own shadow or border replaces them.
- A text field, text area, combo box and editor have a 1 px edge in the theme's `track` colour at rest, over the edge of their box so that nothing moves, and a disabled one has the disabled fill, disabled text and a fainter edge and shows no selection, caret, search match or bracket mark (its diagnostics stay). The edge is at least 3:1 on the window, surfaces and popups of the built-in themes, which took a lighter dark `track` (`#6e7f96`, was `#5f6f84`; the grooves of sliders and progress bars and an off switch follow it), and `Theme::contrast_issues` checks `track` on `popup`. The fill was 1.15:1 on the light window, so a field was nearly invisible, and a disabled field looked like an enabled one holding a placeholder. The focus ring and a form field's error outline are drawn over the edge, high contrast keeps its 2 px border, and a style's own `border_color` replaces it.
- Changing a node that casts a shadow repaints as far as the shadow reaches. Only its box was repainted, so a shadow that changed or moved could leave a stale edge behind.
- What a scroll area with a border scrolls is cut inside the border, as CSS cuts overflow at the padding box. It was cut at the outside of the box, so rows slid over the border at the top and bottom.
- The code editor's find bar was one line about 1,060 px wide, so in a narrower editor it was clipped: the count was cut and the close button fell outside the editor. Its search field, buttons, options and count wrap onto further lines now, the close button stays at the end of the first line, and the replace row wraps too.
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
- Opening a data grid cell editor on a row in view no longer scrolls the body: a node focused in the frame that declares it is scrolled into view after layout places it, not from its stale bounds.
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
- A node whose `Style::transform` changed without a transition (a gesture zooming, panning or turning a photo) repainted only its layout box, leaving stale pixels where the transform had drawn it. Damage now covers where a transformed node was drawn and where it is drawn, cut by its ancestors' clips; an animated transform damages that too instead of the whole window.
- A double click in a text field selects the word and a triple click all of the text; a password field selects all on either. Tests with a stopped clock that press one spot twice need `Context::set_now` between the presses.
- With a menu of a menu bar open, hovering another heading switches to it, and Left and Right move to the neighbouring menu.
- Menus show every item the window has room for instead of scrolling after eight.
- On Windows a dropped file lands where it was released; `glassmere-win32` gains `cursor_position`.
- The inspector's Events tab lists keyboard events, without what is typed into password fields.
- `docs/platform.md`, `docs/architecture.md` and `docs/styling.md` now say what the code does: an explicit graphics backend that cannot start falls back to the CPU renderer, a list is updated from `GridMsg` by the application (only a grid has `GridState::apply`), and `wrap` does not inherit.
- `docs/architecture.md` no longer lists type-ahead for lists and trees (typing in a grid starts a cell edit on a text or number cell), `docs/limitations.md` says which clipboard failures are logged, and the examples in the docs of `TextInput` and `ComboBox` show the calls as they are.
- The first screen of the `cargo generate` template, and three programs of the book, showed a text field that was collapsed to nothing, with no padding and square corners: they passed `Style::default()` to it, which replaces the field's style, and put it in a row as wide as its content. They start from `Style::button()` with the field's padding and height now, and the row stretches. The `style` documentation of `TextInput`, `ComboBox`, `Autocomplete`, `DatePicker` and `TimeInput` says that nothing is merged.
- `VirtualListOptions::fill` now works for `Ui::data_grid`. The grid's own column took only its width from the options, so a filling grid was as tall as its header and the rows had no room. It is now as tall as the room its parent leaves, with the header and footer inside it, as a list or tree is.
- The focus ring of a node with rounded corners and no opaque background was four square bars. It is now a stroked rounded outline for every node with a radius, drawn inside its box over its fill. A node with a gradient or a translucent background no longer loses it while focused: the old ring replaced the fill of an opaque node with the focus colour and drew the background back inside it, and skipped the gradient.
- Escape in a text field that is not composing reaches the dialog, popover or command palette around it. The field used to swallow it.
- Ctrl+C and Ctrl+A (Cmd on macOS) copy and select on selectable labels and read-only editors. The winit host sent them only to editable ones.
- A press on a rich editor's toolbar button leaves the focus with the text, so a press dragged off the button (or cancelled by Escape) no longer strands the focus on the toolbar, where typed text went nowhere.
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
- The examples: `memo` scrolls its list inside the window, shows the true declared count and right-aligns the prices; `layout` needs no sideways scroll at its default size; `animations` has readable text on its Colour button in both themes; `ide` writes "1 error"; `images` keeps its badges still when Like becomes Unlike; `controls` shows the label of its painted switch and ends the underline of its painted link with the text.
- A wheel turned over an open menu or list no longer moves a tab strip, or anything scrolled sideways, underneath it. In a short window the menu did not scroll until the strip behind it had reached its end.
- The GPU renderer draws square rectangles with hard edges, so the rows of a selection in a text area no longer show a line between them.
- Touch. A finger drives a custom widget that hears the pointer (unless its role is pressed like a button's) and an event area that captures and consumes it, and other event areas hear a tap; before, neither got anything from a finger. A finger drags a scrollbar thumb. Two fingers drive two such widgets inside one scroll view. A finger that pans leaves the keyboard, the caret, the page and text being composed alone. A tap, or a pan over plain scroll areas, no longer runs a view covered by `App::view_state`, a fling of a virtual list declares the rows it reaches, a pan goes on after the finger leaves what it started on, and a data grid no longer jumps when panned.
- A mouse drag on a custom widget that takes no focus lost the moves and the release once outside it, and all of them inside a scroll view.
- A wheel turned over a popover, a dialog and its scrim, a floating dock panel or a toast no longer scrolls what lies underneath.
- Nor does the pointer there reach what lies underneath. A custom widget or event area under a popover heard the moves and the press and never the release, a drag source under it could be picked up, a drop target took a drop, a context menu opened, a press could page the scrollbar behind it, and a gesture area inside a popover lost its contact to one underneath.
- A modal dialog keeps the commands and shortcuts declared outside it from firing while it is the top one. Ctrl+N or a menu pick reached a window-level command behind a "Save changes?" dialog; only a command declared inside the dialog, or in a layer above it (a menu or popover opened from it, a dialog declared inside it or after it), takes a shortcut or an `Event::Command` now, and the others are ignored until it closes. That includes a Quit of the native menu or the tray, and the window's shortcuts while a command palette is open. A command meant to work in a dialog is declared inside it; a non-modal dialog blocks nothing.
- A `Ui::text_area`, or a code or rich editor given no height, with nothing to grow into was laid out zero high and could not be seen or pressed. It is now at least two lines high.
- A text area, code editor or rich editor dropped its input-method composition neither when it lost the keyboard nor when it became read-only, and went on drawing the uncommitted text.
- Rich text Markdown reads back what it writes: backticks in code spans and code blocks, parentheses and backslashes in link targets, bold next to italic, and underscores at the edge of a word, which are now escaped.
- The software and embedded renderers no longer leave seams between rectangles that meet at a fractional position.
- Task keys belong to the `Effects` they are used on. Two components, or a component and its parent, that spawned under one key such as "load" cancelled each other's jobs, and `Effects::cancel` and `Effects::running` in one component reached another's. `Effects::map` now gives a component keys of its own; see [MIGRATION.md](MIGRATION.md).
- On Windows a click that came with no pointer move after the pointer re-entered a window at the spot it left from (a jump from another window or the title bar, as remote desktop, assistive and test tools do) did nothing: the press is placed where Windows says the cursor is, and a title-bar leave that arrives after the pointer is back in the window no longer clears the hover.
- A job started with `Effects::spawn` or `Tasks::spawn` runs on a thread named `glassmere-task` (with the key, for `Effects::spawn`). A panic in it is logged as an error on the `glassmere::diagnostics` target, and a thread the OS cannot make is logged instead of panicking the caller.
- `TaskSender::send` and `send_blocking` hand the value back as an error once the job was cancelled or superseded, instead of queueing it, so a stale job no longer takes room in the mailbox from the one that replaced it.
- `RichDocument::from_markdown` takes time in proportion to the text. Many openers with no closer in a line (`[`, `<u>`, `[x](`, `[` before a `](` with no `)` after it, backticks) made it quadratic; a closer that is not there is now looked for once per line.
- Shaping text for `TextSystem::geometry` and `geometry_rich` takes time in proportion to the glyphs of a run. One very long line took 16 times as long for four times the text, and each line of a wrapped paragraph walked the whole paragraph.
- `RichDocument::insert_text("")` with nothing selected is no longer an edit: it left an undo step, dropped the redo steps and advanced `revision()`, so an empty paste or input-method commit lost the user's redo history.
- A progress bar with little progress no longer draws past the end of its track.
- Muted text has more contrast in both themes, and a hint or date under the pointer stays readable.
- The designer saves through a temporary file renamed over the file, so that a watcher or another editor never reads it empty. A failed write stays on screen until a write succeeds, where selecting another element hid it, and `Msg::Move` leaves the selection alone when the file would not parse. After the file is changed elsewhere the selection is kept only where the element with its number is the same kind, class and text; elements are renumbered by any change, so `Msg::Delete` and `Msg::Move` could act on another one.
- The loop of `examples/embedded-firmware` reads the touch controller once per turn, as `docs/embedded.md` does. It read it twice, so a finger that lifted or landed between the reads lost the release or the press and left the button stuck. The thermostat writes `-0.5 °C` where it wrote `0.-5 °C`, and `Board::sleep` says that an interrupt that fired since the last poll must make it return at once.
- Examples: the Theme box of `controls` changes the theme, and the focus ring of its custom toggle goes round the pill without the knob covering it; `theming.style` colours the slider thumb with its accent and its light theme is readable; the panel of `embedded` keeps the pointer.
- A press outside an open popover closes it also when it lands on a text field, slider, split divider, dock handle, list row, scroll bar, text area or rich editor. Only a press that no widget took for itself closed it.
- A rich editor lays its blocks out again when its inherited font family, line height, letter spacing or text alignment changes, for instance with a theme switch. It kept the old layouts, so the caret, selection and hit testing disagreed with the text that was drawn.
- A job superseded or cancelled by an `update` no longer sends anything to `update` from the same batch: its results that batch had already taken from the queue are dropped too, so a search typed fast showed the previous query's hits before its own.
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
- A slider's misuse message names the `min`, `max` and `step` it was given.
- `StyleSheet::parse` skips a UTF-8 byte order mark at the start of the text, as the markup parser does; a sheet saved by Notepad failed on its first line.
- `StyleSheet::parse` returns an error for rules and `var()` fallbacks nested more than 16 levels deep, which overflowed the stack, for a value of more than 65,536 bytes once `var()` is replaced, which a few short lines could grow to gigabytes, and for variables that hold more than 1 MiB together, which a line copying a large variable grew by 64 KiB each.
- `DockLayout::parse` returns an error for splits nested more than 64 levels deep; a few thousand levels overflowed the stack.
- A label whose `text_overflow` changes from `Ellipsis` to `Clip`, or that starts to wrap, draws its whole text again; it kept drawing the cut it had.
- A data grid editor closes when the draft parses to the value the cell already holds (`30.0` over `30`, a number clamped to the maximum it is at); it stayed open and ignored Enter and Tab until Escape. Typing text while the cursor is on a bool cell no longer toggles it.
- After a frame was skipped or has to be retried (occluded, outdated or lost surface, a timeout), the next frame redraws the whole window; it redrew only its own damage and left what the skipped frame changed stale.
- The inspector's details panel lists the rest of the node's style that differs from the default (margin, border, opacity, z-index, hidden, offset, transform, cursor and the like); it showed 29 of the 70 fields, and none of those that tell why a box is where it is.
- The `bench` example, which makes the table of `docs/performance.md`, moved from `glassmere-core` to `glassmere-bench` (`cargo run -p glassmere-bench --example bench --release`) and runs on the benchmark crate's table, outline, source and wall apps, which it had written a second time; its phases and counters are the same. It warns on a debug build.
- `LiveMarkup` says so over the view when its file is not UTF-8 text (a UTF-16 save from Notepad or PowerShell), and keeps the last good version; it showed nothing new and no message.
- The mark of a collapsed node in the default `Ui::tree_view` row, of a collapsed property grid group and of a submenu row is `◂` in a right-to-left window, pointing toward what opens as `▸` does in a left-to-right one. The built-in embedded fonts gain that glyph. The keys keep their left-to-right meanings, as [limitations](docs/limitations.md) says.
- A two-digit year typed in a date field no longer overflows when `today` is at the end of the `i32` year range; it panicked in a debug build and wrapped in a release one. The year nearest `today` that does not fit in an `i32` reads as no date.
- The ring around the day a calendar's keys are on has the round corners of the other focus rings (arcs), where they were flatter curves.
- A submenu of a native menu (the `platform` feature) is greyed while none of its commands can be chosen, as the drawn menu greys it; it was always enabled.
- `LiveMarkup` says so over the view when its file cannot be read (a path that is not there, a file another program has locked), and keeps the last good version; it showed nothing. The line is drawn in the theme's `danger` and `window` colours, no longer a fixed dark red.
- `glassmere-designer` with a mistyped option (`--styel x.style`) prints the usage and exits with 2, where it created a file with the option's name; a file it cannot create or read is named in the error, and its event log keeps the last 200 lines, where it grew without bound.
- The inspector opens the collapsed nodes above a node it is asked to show (a diagnostic's node), so that the node's row is in the tree; it was selected in a row that was not there.
- `Markup::parse` takes time in proportion to the source: each element and property found its line by counting from the start of the file, which made a large file quadratic. `len(list)` in an expression no longer copies the list.
- Closing the main window with `Effects::close_window` saves its `AppOptions::window_state`, as closing it by hand does; it lost the window's place and size.
- A window the application opened that fails to open or to draw a frame (a stylesheet that does not parse, a surface that cannot be made, a frame that cannot be presented) is closed alone and reported, and the application is told as for any window closed from outside (`App::window_closed`); it no longer ends every window. The main window's error still ends `run` with its `RunError`.
- The single-instance listener (`AppOptions::single_instance`) reads at most 16 connections at a time, closing the rest, and waits briefly after a connection it could not accept instead of spinning on the error.
- `GLASSMERE_SYSTEM_MOTION=off` keeps the system's reduced-motion preference from being asked at all on Linux, as `AppOptions::reduced_motion` documents; the `gsettings` tool was still started, and only its answer was ignored.
- `glassmere-dev` makes its state directory with a name that is not taken, owner-only on Unix, where it reused a directory of the same name in the temporary folder; the state a restarting app saves is written through a temporary file and renamed, so a restart never reads half of it.
- On Windows 10 1809 the menu bar's dark dropdowns (`platform` feature) are not asked for through uxtheme ordinals that are another function there; they need build 18362 (1903) or later.
- A scene that needs more vertices than the device's largest buffer holds (`max_buffer_size`) drew with a failed buffer creation. The wgpu renderer keeps what fits, in painter's order, and drops the draws past it.
- The software renderer's stroke culling reached out twice the width, so a mitred corner of a stroke with a `miter_limit` over 4 was cut where its tip crossed the edge of the frame or of the damaged region. It reaches out by the miter limit.
- A panic inside `CpuRenderer::render_damaged`, caught by the host, left the renderer sure that its target held the last picture, so the next damage-only frame painted its region over a blank buffer. That frame is painted whole.
- `Theme::contrast_issues` also checks the focus ring on popups and rows, the toast marks `success`, `warning` and `danger` on a popup (3:1), `danger` as a form error message on the window and surfaces, and `text-muted` on a control (4.5:1). A custom theme that passed before can report these now.
- `ToastSender::send` keeps at most 256 toasts waiting for the window and drops the oldest past that, where a worker that sent faster than the window took them grew the list without bound. Its documentation says the wake function runs on the sending thread.
- A looping animation (a spinner, a pulse) counted its cycles in `f32`, so after a few days of running it moved in steps of a quarter cycle or worse. It counts them in `f64`.
- A message argument made from an `f32` shows its shortest form: `0.1_f32` was written `0.10000000149011612`. The docs of `MessageArg::Number` say that an integer past 2^53 is not held exactly.
- A grid `areas` template of 65,535 or more rows or columns is an error (it wrapped the `u16` the layout engine counts in and gave a wrong grid). `Style::set_property` leaves the style as it was when it fails; `hover.background` with a bad colour left an empty set of state paints behind.
- `NumberOptions::constrain` returns a finite number for a finite one on an option with no maximum; past about 1.8e299 it returned infinity, as it rounded to nine decimals by scaling up first.
- A dock layout read from text with a window id of 2^64 - 1 no longer panics (a debug build) or reuses id 0 (a release build) when a panel is moved to a new window; `DockLayout::move_panel` returns false and changes nothing.
- The winit host sets the input method purpose to password while a password field has the keyboard, so that an input method does not learn or suggest from it. Only Wayland acts on the purpose; winit ignores it on Windows, X11 and macOS.
- `TextDocument` and `RichDocument` keep their undo steps within 64 MiB as well as within 1,000 and 300 steps. A few large replacements, or a large rich document, could take gigabytes of history; the newest step is always kept.
- `Path::from_svg_data` takes time in proportion to the data. Each arc walked the whole path to find its start, so a path of many arcs was quadratic.
- `Motion::Lines(isize::MAX)` moves to the end of the document and `Motion::Lines(isize::MIN)` to its start; from below the first line the first panicked in a debug build and went to the start in a release build.
- `RichDocument::from_markdown` ends a code block at an indented closing fence, as it starts one at an indented opening fence; the block ran on to the end of the text.
- Replacing the style sheet with `Context::set_stylesheet` puts back the tokens the old sheet set and the new one does not, where they stayed as the old sheet left them; the sheet is applied again to the theme it was applied to.
- `Ui::tooltip` and `Ui::tooltip_with` called with no widget before them in the same parent are reported as a misuse, as `Ui::popover` is: a debug build panics and a release build adds a diagnostic. They did nothing and said nothing.
- A list, tree or grid with a very large `VirtualListOptions::height` (`f32::MAX` as "unbounded") panicked in a debug build as soon as it was declared, and in a release build a key could not move the selection off the selected row. The window of rows around the selection saturates now.
- On `wasm32-unknown-unknown` the kernel's frame timer and the CPU renderer's called `std::time::Instant::now()`, which panics there, on the first frame. They read no clock on that target now, and `FrameStats` timings and `CpuStats::render` are zero, as the kernel's already were without `std`.
- Pasting a single bracket or quote into a code editor with `auto_close` on inserts just that character, and no longer adds the partner. A host sends a paste as the new `TextEdit::Paste`, and the editor reports it as the new `TextOp::Paste`, which `TextDocument::apply` treats as `Insert`. A paste reaches `update` as `TextOp::Paste`, no longer as `TextOp::Insert` or `TextOp::InsertPaired`; code that matches `Insert` to filter or limit input must match `Paste` too.
- The tooltips of the rich editor's toolbar write the shortcut the host binds (`Cmd+B` on macOS, `Ctrl+B` elsewhere) instead of a fixed `Ctrl`. The five mark messages (`glassmere-rich-bold`, `-italic`, `-underline`, `-strikethrough`, `-code`) take a `{ $shortcut }` argument, in the shipped Czech and German catalogs too; an application catalog that overrides them should write `{ $shortcut }` where the key goes.
- A window's toast queue holds at most 256 toasts, showing and waiting, and drops the oldest past that. A program that raised toasts in a loop, from the view or through `Context::push_toast`, grew it without end; only a `ToastSender`'s inbox was capped.
- A tab strip that scrolls brings its selected tab into view again when it changes width or the tab moves in it (a window or panel resize, a loaded dock layout), and the winit host clips a tab strip's children for accessibility as it does a scroll view's.
- A tab strip's scroll buttons move it when the nearest hidden tab is wider than the strip, a strip's width at a time; they did nothing, so a narrow dock group could not reach its later tabs with them.
- A selected tab wider than its strip is brought into view from its start, so its label shows cut at the end; it was aligned by its end and showed only its close button.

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

[Unreleased]: https://github.com/glassmere/glassmere/compare/v0.2.3...HEAD
[0.2.3]: https://github.com/glassmere/glassmere/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/glassmere/glassmere/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/glassmere/glassmere/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/glassmere/glassmere/compare/v0.1.9...v0.2.0
[0.1.9]: https://github.com/glassmere/glassmere/compare/v0.1.8...v0.1.9
[0.1.8]: https://github.com/glassmere/glassmere/compare/v0.1.7...v0.1.8
[0.1.7]: https://github.com/glassmere/glassmere/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/glassmere/glassmere/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/glassmere/glassmere/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/glassmere/glassmere/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/glassmere/glassmere/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/glassmere/glassmere/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/glassmere/glassmere/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/glassmere/glassmere/releases/tag/v0.1.0
