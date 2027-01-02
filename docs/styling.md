# Styling

A `Style` belongs to one node, a `Theme` to a window (`Effects::set_theme` changes it in every window of the application), and a `StyleSheet` names styles so they can live in a file. Everything here is plain data.

## Style

`Style` is a builder. Sizes are `Length::Auto`, `Px(f32)` or `Percent(f32)`:

```rust
let card = Style::default()
    .width(Length::Percent(1.0))
    .padding(12.0)
    .gap(8.0)
    .radius(8.0)
    .background(ui.theme().surface)
    .shadow(Shadow::lift(Color(0, 0, 0, 80), 12.0, 4.0));
```

Layout is Taffy's: flexbox for `row` and `column`, grid for `Ui::grid` with `columns`, `rows`, `auto_columns`, `auto_rows`, `auto_flow`, `areas` and `area`. Children do not shrink unless `shrink` is set. A percentage width on a grid item is a fraction of the item's cell, not of the grid container (50% of a 200 px cell is 100 px); leave `width` at `Auto` to fill a cell. `Align::Baseline` lines the children of a row up by the baseline of their first text, so labels of different sizes sit on one line.

A grid has the CSS shapes for its tracks and placement:

- `Track::auto_fill(tracks)` and `Track::auto_fit(tracks)` repeat as many times as fit. Their tracks need a definite size (`Px`, `Percent`, or a `MinMax` with one), so `auto_fill(vec![Track::MinMax(TrackSize::Px(120.0), TrackSize::Fr(1.0))])` makes as many columns of at least 120 as the width holds. `auto_fit` collapses repetitions no child landed in, so the others grow into the space; `auto_fill` keeps them. `Track::repeat(n, tracks)` repeats a fixed count and takes `MinMax` inside. Repeats apply to `columns` and `rows`, not to `auto_columns` and `auto_rows`, and do not nest.
- `row_gap` and `column_gap` override `gap` on one axis; `gap` sets both.
- `auto_flow` is `AutoFlow::Row`, `Column`, `RowDense` or `ColumnDense`. Dense packing lets a later, smaller child fill a hole an earlier larger one left, so children can end up out of order. It matters for children that span tracks without a fixed position: `GridArea::auto_span(columns, rows)`, or a `GridArea` with a line of 0 on one axis.
- `areas` names regions, one string per row: `.areas(["head head", "side body", "foot ."])`, with `.` for an empty cell. A child picks one with `area_name("body".to_owned())`, wherever it is declared. Every row needs the same number of cells and a name must cover one rectangle; otherwise `Ui::grid` reports misuse: a debug build panics with the reason, and a release build leaves the grid out and reports a `DiagnosticKind::Misuse` diagnostic. A child whose name matches no area is placed outside the explicit tracks, on implicit ones.

Text properties (`foreground`, `font_size`, `font_family`, `font_weight`, `italic`, and `text_align`, `line_height`, `letter_spacing`, `direction` and `base_direction`, described below) are optional and inherit from the parent. Padding, gap and `wrap` do not inherit: `wrap` is a plain value on every node, `TextWrap::None` unless it says otherwise. Backgrounds default to a theme token per widget kind.

Pointer and focus states are overrides on top of the base style: `on_hover`, `on_pressed`, `on_focused` and `on_disabled`, each taking a `Paint` (background, foreground, radius, opacity, transform). They repaint; they never lay out again. A button with an opaque background of its own is shaded from it under the pointer and while pressed, away from the lightness of its text; one without takes the theme's `control-hover` and `control-pressed`. Disabled, a button's own background is mixed half way with `control-disabled` (a transparent one stays as it is, and the text changes to `window` or `text` where `text-disabled` cannot be seen on it); `on_disabled` replaces that.

### Margin and border

`Style::margin(8.0)` keeps 8 px clear outside the box on every side; `Style::margin_edges(Edges::new(top, right, bottom, left))` sets each side, and `Edges::xy(horizontal, vertical)` and `Edges::all` are shorter. A margin is not part of the box: the box keeps its size, the pointer over the margin is not over the box, and neighbours stay that far away. Margins do not collapse into each other as they do in a web page's block layout; they add, as they do in its flex layout.

`Style::border(2.0)` draws a border `2` px wide along the edge of the box, inside it, in `border_color`, or in the theme's `track` colour when none is set. It follows `radius`, or the four corners where `radius_corners` is set. A border takes room like padding does: the content starts inside both, `Style::inset()` is the sum of the two, and a box that sizes itself grows by it. A focus ring sits inside the border. A text field, text area, rich editor or combo box with no `border_color` of its own has a 1 px edge in `track` over the edge of its box at rest, which takes no room; it is half way to the `control-disabled` fill while the field is disabled, and the focus ring and a form field's error outline are drawn over it.

In a stylesheet: `margin: 8` (all sides), `margin: 4 8` (vertical, horizontal), `margin: 1 2 3 4` (top, right, bottom, left), `margin-top` and the other sides, `border: 2 #475a7a` (width and an optional colour), `border-width` and `border-color`. `padding` takes one to four numbers in the same way; see [Padding per side](#padding-per-side).

### Wrapping rows

`Style::wrap_items(true)` on a row or a column starts a new line when the next child does not fit along the main axis, as `flex-wrap: wrap` does, instead of overflowing it or, with `shrink`, squeezing it. The `gap` is the room between lines as well as between children. A stylesheet takes `wrap-items: true`. `Style::align_content(Justify::SpaceBetween)` (stylesheet `align-content`) shares the room left across the container among its lines, as `align-content` does; left unset, the lines are stretched as the layout engine does. A row that wraps needs a width to wrap at, from `width`, a parent that gives it one, or `Length::Percent`.

### The focus ring

A focused widget outlines itself with a ring: a stroke 2 px wide in the theme's `focus` colour, drawn inside the widget's box along its rounded edge, over its content and children. On a custom widget a line 1 px wide in the theme's `window` colour runs along the ring's inner edge, so that the ring shows whatever the widget painted. A widget whose `radius` is no larger than the ring's inset plus its border gets four straight bars; any other gets a stroked rounded path.

The ring follows how focus was given, as it does in a browser. A widget that takes no typed text shows it after the keyboard, Tab and the arrow keys, and not after a click or a touch; the next key that does something brings it back, and the next press hides it again. A field you type into always shows it, because it is where the text goes. A window shows it from the start, until the first press.

`Style::focus_ring(FocusRing::new(3.0).color(color).inset(2.0))` sets the width, the colour and how far the ring sits inside the edge, for one widget; `Style::no_focus_ring()` draws none, for a widget that shows focus some other way. The ring stays inside the widget's box: an inset below 0 counts as 0. A scroll area is the exception, as what it scrolls reaches its edge: with no inset of its own, its ring goes around it where its parent has room for that, and inside it where not. The colour of the default ring is the theme's `focus` token.

### What takes focus

Buttons, fields, checkboxes, sliders, lists, links and the like take focus from a click and from Tab, as does the selected tab of a tab strip. A disabled widget does not. A container that only lays things out does not: a column, a row, a grid, a container. Clicking one of them, or empty space inside a scroll area that has nothing to scroll, focuses nothing.

Two kinds are in between. A scroll container takes focus only while it scrolls, because the arrow keys and Page Up and Page Down act on the one that has it; one that fits its content is layout, and is skipped. A pane divider takes focus so that the arrow keys, Home and End can move it, and shows its ring after the keyboard like anything else.

`Style::focusable(false)` takes any widget that would take focus out of the focus order, and a click on it takes focus away from whatever had it, as a click on empty space does. It still reacts to the pointer: a button with `focusable(false)` can be clicked and cannot be tabbed to. Use it for what is only for the mouse, or what shows its state some other way.

### The pointer

Over a widget that takes a press the pointer is a hand, over a text field or selectable text it is an I-beam, over a divider it is the resize pointer of its direction, and over a layout container, a scroll area or a disabled widget it is the arrow. `Style::cursor(Cursor::Grab)` sets another for one node and for everything inside it that sets none of its own, so a container can give its whole area a pointer. `Context::cursor(id)` is the answer a host shows; the winit host takes it from the hovered node. `Style::focusable` has no part in it: a button with `focusable(false)` still shows the hand. To show the arrow over every pressable widget, as a browser does, set `AppOptions::pressable_cursor` (or `Context::set_pressable_cursor`) to `Cursor::Default`; text fields keep the I-beam and a node's own `Style::cursor` still wins.

## Theme

`Theme::dark()` and `Theme::light()` are the two built in, and `Theme::high_contrast()` and `Theme::high_contrast_light()` are the pair for high contrast, which the host shows by itself while the system's high-contrast setting is on (see [accessibility](accessibility.md#high-contrast)). Every colour is a named token:

`window`, `surface`, `popup`, `control`, `control-hover`, `control-pressed`, `control-disabled`, `text`, `text-muted`, `text-disabled`, `accent`, `focus`, `selection`, `highlight`, `selection-inactive`, `row`, `row-alternate`, `track`, `thumb`, `scrollbar`, `scrim`, `popup-border`, `shadow`, `success`, `warning`, `danger`.

`success`, `warning` and `danger` mark toasts of those kinds (`accent` marks an informational one), and are there for an application's own status colours too, so that `token danger #c0392b` in a stylesheet changes them everywhere.

A selected row of a list, tree or grid has the `selection` fill and, over it, a 2 px `accent` bar 3 px in from its start edge (the right edge in a right-to-left window), held in 6 px from the row's top and bottom, so that the 2 px focus ring of a focused list is not over it; the selected tab of the default tab look has a 3 px `accent` underline along its bottom edge. The fill alone is under 3:1 against the other rows (1.1:1 in the light theme), so the bar and the underline are what show the selection to someone who cannot tell the fills apart. They are painted inside the box and take no room, a hovered or current row has none, and a tab strip given a `TabStyle` has none either, since its `active` style is the application's own. The bar is drawn over the row's content, so that a child with a fill of its own (a grid's current cell) does not hide it: the content of a row you declare with `virtual_list_with` or `tree_view_with` should start 6 px or more from the start edge (`padding: 6`, as the built-in rows have), or the bar is over its first glyph. A text field, text area, rich editor, combo box or cell editor in the row that has the keyboard and covers the bar, as the editor of a grid's first column does, has none while it has the keyboard; any other control there, such as a button, does not hide it. Keep `accent` at 3:1 or more against `selection`, `row` and `row-alternate`: `Theme::contrast_issues` checks it. A `token accent` in a stylesheet applies to the dark and the light theme alike, and the two selection fills are too far apart for one colour to hold 3:1 on both: `#1a9c8f` is 1.9:1 on the dark theme's `selection`. Pin a theme with `theme dark` or `theme light`, or set `token selection` as well, and test the result with `Theme::contrast_issues`. `Style::accent_color` on the list gives its bar another colour, or none ([the accent colour](#the-accent-colour)).

`Theme::token` and `Theme::set_token` read and write them by name. `Effects::set_theme` changes the theme at run time. `AppOptions::theme` is `ThemeChoice::System` (follows the OS light or dark setting) or `ThemeChoice::Fixed(theme)`.

`Theme::contrast_issues()` lists the token pairs whose contrast is under the WCAG 2 AA minimum (see [accessibility](accessibility.md#contrast)), so a test can check a custom theme or stylesheet.

A theme carries colours and the base font. Spacing, radii and control sizes are per-style values. Quads and custom widgets that hard-code `Color::rgb` do not follow a theme switch; read `ui.theme()` instead.

### The accent colour

`Style::accent_color(color)` (stylesheet `accent-color: #c0392b`) replaces the theme's `accent` for one widget, as CSS's `accent-color` does. With none, or `auto` in a stylesheet, the widget uses `theme.accent`. It colours what shows a widget's state: the box of a check box or radio button and the track of a switch when on, the filled part of a slider, a range slider or a progress bar, the dots of a spinner, and the bar of a selected row of a list, tree or grid (set it on the list, tree or grid, whose rows take it). It colours nothing else: links, the focus ring, drop targets and the underline of the default tab look stay the theme's `accent`. A tab strip given a `TabStyle` draws its own underline.

The property is not inherited, so setting it on a column does not tint the check boxes inside, and a list's colour does not reach the check boxes in its rows. A builder's `.style(..)` replaces the widget's default style, so a style that sets only `accent_color` gives a switch or a slider no size and no padding: start from the style the widget has, such as `Style::toggle()` for a check box, radio button or switch, and set the colour on it. A progress bar or spinner draws `foreground` where one is set, and `accent_color` only where it is not. A disabled widget keeps its disabled colours.

What is drawn on the accent, the tick of a check box or radio button and the knob of a switch, is the `window` colour as on the built-in themes. When that has less than 3:1 against the accent, and less contrast than the `text` colour has, it is `text` instead: a dark accent on the dark theme gets a light tick. The check applies to `theme.accent` too, so a custom accent that is close to `window` still shows its tick; the four built-in themes are drawn as they were. The accent against what is around it, a dark one on the dark theme's window, say, is yours to keep at 3:1: `Theme::contrast_issues` checks the theme's `accent`, not the colour of a widget. `examples/theming.rs` has an amber check box and switch.

`Color::TRANSPARENT` as the colour of a list, tree or grid draws no bar on the selected row. The selection's fill alone is under 3:1 against the other rows, so an app that hides the bar takes on what the bar is for: show the selection some other way, or keep it at 3:1.

## Stylesheets

`AppOptions::stylesheet` names a file that is installed when the window opens; if it is missing or does not parse then, `run` returns the error. `AppOptions::stylesheet_text` is a sheet compiled in with `include_str!`, for a program that runs where the file is not: it is installed when `stylesheet` is not set or its file is missing, which is then not looked at again, and a file that exists wins. Give both, the path for development (`concat!(env!("CARGO_MANIFEST_DIR"), "/assets/app.style")` is the place on the machine that built the program) and the text for what ships. A mistake in the text ends `run` with an error, as one in the file does. Afterwards the host looks at the file's modification time and size every 100 ms for two minutes after the window opens and after each time a sheet is installed or fails to load, and every 500 ms otherwise. A changed file is read once its time and size have stayed the same for 40 ms; one that is empty or missing is read 500 ms after the change was first seen, so that a save in progress is not shown. A sheet that fails to parse is reported (as a `tracing` warning when a subscriber collects it, on standard error otherwise) and the last good one stays. `StyleSheet::parse` reads text directly, and `style_sheet!("styles/app.style")` parses a file while the crate compiles, so an unknown property is a build error naming the line. `ui.class("name")` returns the style of a class and records a warning when it is missing.

```text
// comments start with //
theme dark                  // optional base theme; the tokens below overlay it
token accent #1a9c8f

class primary {
    background: #1a9c8f
    foreground: #ffffff
    padding: 12
    radius: 8
    hover.background: #22b0a0
    pressed.background: #157d72
}
class danger extends primary { background: #c0392b }
```

One property per line, or separated by `;`. Colours are `#rrggbb` or `#rrggbbaa`. Without a `theme` line a token overlays whichever theme is active, so an OS light and dark switch keeps the application's accent. With one, that theme is the base whatever is asked for: while the sheet is installed, `Effects::set_theme` and the OS light and dark switch leave the theme as the sheet says.

### Variables

A line outside any class declares a variable, `--name: value`, with one or more declarations per line separated by `;`. A name is `--` followed by ASCII letters, digits, `-` or `_`. `var(--name)` stands for its value wherever a value is written: in a property, in a `token` line, or in another variable. `var(--name, fallback)` uses the fallback, which may itself contain `var()`, when no variable of that name has been declared.

Variables are read from the top of the sheet down, with one scope for the whole sheet, and they are replaced before the value is parsed. So a variable can use only the ones declared above it, a later declaration of the same name replaces the value for the lines below it, and a variable that uses itself is an error. Using one before it is declared is an error naming the line (`unknown variable`) unless a fallback is given. A value is checked where it is used: `--size: wide` is fine until a `padding: var(--size)` reads it. Text inside double quotes is left alone, so `"var(--x)"` is a font name. A value may be at most 65,536 bytes once its `var()` calls are replaced, all the variables together at most 1 MiB, and `var()` fallbacks may be nested 16 levels deep; more is an error naming the line.

Variables are plain text for the sheet and not theme tokens. `var()` never reads a token, and a class holds literal colours, so a colour taken from a variable does not follow a theme switch; the value of `token accent var(--brand)` is the one the sheet gives it, as `token accent #1a9c8f` would be. There is no per-class scope and no cascade.

### Nesting

A class may contain `&:state` and `&.name` blocks, on their own lines or on one line with the class:

```text
--brand: #1a9c8f
--brand-light: #22b0a0

class card {
    background: var(--brand)
    padding: 12
    &:hover { background: var(--brand-light) }   // the same as `hover.background: ...`
    &:disabled {
        background: #3a4a4f
        opacity: 0.6
    }
    &.selected {                                  // the class `card.selected`
        background: #ffffff
        &:hover { background: #e6fffb }           // the state of `card.selected`
        &.compact { padding: 6 }                  // the class `card.selected.compact`
    }
}
```

- `&:hover`, `&:pressed`, `&:focused` and `&:disabled` set that state's properties, the ones a `hover.`-prefixed line can set (`background`, `foreground`, `radius`, `opacity`, `translate`, `scale`, `rotate`), without the prefix. A state block holds properties only.
- `&.name` is the class `parent.name`, written as `class parent.name extends parent { ... }` would be, and found with `ui.class("card.selected")`. It starts from the finished parent, whatever lines come after the block, and its own lines override it. `name` is letters, digits, `-` and `_`. Like `extends`, it is a copy: a class that extends `card` does not get `card.selected`.
- In one class, `&:state` blocks and `hover.`-prefixed lines apply in the order written, so the later line of a property wins. A second `&.name` block with the same name replaces the first, as two classes of one name do.

A nested rule that does not start with `&:` or `&.` is an error. A class is a named style, not a selector matched against a tree, so there are no descendant or child selectors (`.title { }`, `& .title { }`, `&>.title { }`), no `&.a.b` or `&.a:hover` in one block (nest `&:hover` inside `&.a`), no `&` elsewhere in a selector, and no nested `class`. Nesting is flattened into ordinary classes while the sheet is parsed. Rules may be nested 16 levels deep.

| Group | Properties |
| --- | --- |
| Size | `width`, `height`, `min-width`, `max-width`, `min-height`, `max-height` (`auto`, `50%`, `120`), `aspect-ratio` (`auto` for none), `grow`, `shrink` |
| Spacing and shape | `padding`, `gap`, `radius` (one to four numbers, as CSS's `border-radius` reads them: `radius: 8 8 0 0` rounds the top two corners; `radius-top-left`, `radius-top-right`, `radius-bottom-right` and `radius-bottom-left` set one), `opacity` |
| Alignment | `align-items`, `align-self`, `justify-self` (`start`, `center`, `end`, `stretch`, `baseline`; the two `-self` ones also `auto`), `justify-content` (also `space-between`, `space-around`, `space-evenly`) |
| Grid | `columns`, `rows`, `auto-columns`, `auto-rows` (`120 50% 1fr auto minmax(100, 1fr) repeat(3, 1fr) repeat(auto-fill, minmax(120, 1fr))`), `row-gap`, `column-gap` (`gap` sets both), `auto-flow` (`row`, `column`, `row dense`, `column dense`), `areas` (`"head head" "side body"`, `.` for an empty cell), `area` (`column row [colspan rowspan]`, `auto` for a line left to auto-flow, or an area name such as `body`) |
| Colour | `background`, `foreground`, `accent-color` (a colour, or `auto` for the theme's `accent`; see [the accent colour](#the-accent-colour)), `shadow` (`x y blur [spread] colour [inset]`, or `none`; as in CSS's `box-shadow`, `blur` is the blur radius, twice the standard deviation that `Shadow::blur` takes, so `shadow: 0 4 12 #0008` is `Shadow::lift(.., 6.0, 4.0)`), `gradient` (`x1 y1 x2 y2 colour colour ...`, two or more colours spread evenly, or `radial x y x2 y2 colour colour ...`, or `none`), `scroll-fade` (`length colour`, or `none`; see [fading at the edges](#fading-at-the-edges)) |
| Text | `font-size`, `font-weight`, `font-family` (`sans`, `serif`, `monospace`, `"Name"`), `italic`, `wrap` (`word`, `none`), `direction` (`ltr`, `rtl`) |
| Image | `background-image` (`url(panel.png)`, relative to the sheet's folder when the sheet is loaded through `AppOptions::stylesheet` or after `StyleSheet::rebase`, or `none`), `background-fit` (`cover`, `contain`, `fill`, `none`), `background-slice` (nine-slice insets in image pixels: one, two or four numbers, or `none`), `background-tint` (`foreground`, a colour, `none`) |
| Motion | `translate` (`x y`), `scale` (`factor` or `x y`), `rotate` (clockwise degrees), `transition` and `layout-transition` (`150ms ease-out [delay]`; `transition: none` for none), and `enter-` / `exit-` prefixed `opacity`, `translate`, `scale`, `rotate`, `transition` |
| States | `hover.`, `pressed.`, `focused.`, `disabled.` before `background`, `foreground`, `radius`, `opacity`, `translate`, `scale`, `rotate` |

The table is not all of them (the complete list is in the `StyleSheet` documentation, and a test keeps it in step with the parser): `align-content`, `wrap-items`, `reverse`, `flex`, `basis`, `margin` and `border` with their sides, `padding-` sides, `text-align`, `text-decoration`, `text-overflow`, `line-height`, `letter-spacing`, `visibility`, `overflow`, `z-index` and `blocks-pointer` are described in the sections below. `background-fit`, `background-slice` and `background-tint` are errors unless a `background-image` comes before them in the class. Easings are `linear`, `ease-in`, `ease-out`, `ease-in-out` and `cubic-bezier(x1, y1, x2, y2)`; a time is a number with `ms` or `s`. A state cannot swap the background image; tint through a state `foreground` instead.

## Motion

`Style::transition` eases a node's background, foreground, radius, opacity and transform when they change. One transition covers all of them; there is no per-property timing and no spring. `layout_transition` animates position and size changes relative to the parent. `enter` and `exit` take an `Effect` (`fade`, `slide`, `zoom`); an exiting node is kept as a copy of what it last drew, outside the layout, until the effect finishes, so nothing reflows around it. `Style::animation` runs `Keyframe`s: `Animation::pulse` and `Animation::spin` repeat forever, and `Animation::new` plays once unless `.repeat(..)` says otherwise. Gradients and shadows are not animated.

Menus, drop-down lists and popovers are the framework's own panels, and `Ui::popup_effects(enter, exit, content)` gives them effects: round the whole view it makes everything that opens over the page fade, and `None` in a part of it takes that back. A popover with an effect in `PopoverOptions::style` keeps its own, a dialog takes one in `DialogOptions::style` (the scrim of a modal dialog fades with it and is not moved), and tooltips and native menus have none.

A dialog panel and a popover get a background, padding, radius, edge and shadow where their style leaves them unset, so a padding or radius of 0 reads as unset. `DialogOptions::bare(title)` and `PopoverOptions::bare()` take the style exactly: nothing is added, a bare dialog draws no heading (its title still names it), and `width` and the fit inside the window stay.

A popover opens below its anchor and flips above it for lack of room. `PopoverOptions::placement` takes a `TooltipPlacement` instead: `Above` or `Below` the anchor, or `Before` or `After` it, level with its top edge and mirrored in a right-to-left window. The `margin` of the panel on the side facing the anchor is the gap.

Ancestors clip to their bounds, so a node that slides or scales needs room inside its parent. A transformed layer is a bilinear-filtered image, so text softens while it is scaled or turned.

`AppOptions::reduced_motion` skips animations. `true` forces them off, and then the system is not asked; `false` follows the system. On Windows the host reads the system's switch for client-area animations (`SPI_GETCLIENTAREAANIMATION`) when a window opens and whenever a window gains focus, and skips animations while it is off. On Linux and the BSDs it asks `gsettings get org.gnome.desktop.interface enable-animations` on a background thread at startup and, at most once a second, whenever a window gains focus, and treats `false` as reduced motion, whatever the desktop; without `gsettings`, that setting or a session bus there is no preference. KDE Plasma's own animation setting is not read and macOS has no preference read yet, so only the application option applies where there is no answer. `follow_system_reduced_motion(false)`, called before `run`, or `GLASSMERE_SYSTEM_MOTION=off` in the environment keeps the host from asking the system on any platform (on Linux and the BSDs that is what starts `gsettings`), and the option alone decides. Otherwise an application cannot turn animations on against the system.

## Images and backgrounds

`Ui::image(&Image, ImageOptions)` and `Ui::image_file(path, options)` show an image; `ImageFit` is `Contain`, `Cover`, `Fill` or `None`, and `ImageTint` is `None`, `Foreground` or `Color`. `glassmere::image::decode` and `load` produce an `Image` from PNG, JPEG, WebP, GIF and SVG; EXIF orientation is applied, and an embedded RGB or grey ICC profile is converted to sRGB (CMYK profiles are ignored, and pixels without a profile are taken as sRGB). `image_file` loads on a background thread and looks at the file's modification time and size every half second, so replacing the file updates the window.

An animated GIF, WebP or APNG decodes to an animated image: `Image::frames` lists the full-picture stills with their delays and `Image::loops` the number of plays (`None` forever), and `Image::animated` builds one from your own stills. `Ui::image` and `Ui::image_file` play it from the moment it is first shown. The window sleeps between frames, wakes at each frame's deadline and repaints only the image's own rectangle; an image scrolled out of view does not run, and with reduced motion the first frame stays. After the last loop it rests on the last frame. A decoded animation keeps all its frames in memory, so one is kept only while they add up to 32 MiB (a 480 by 270 GIF keeps 64 frames, and one of 65 shows its first frame); a longer one shows its first frame, as a still image. A background image always shows the first frame.

`Style::background_image(BackgroundImage)` paints an image over the background colour and under the content, fitted with `Cover` unless `BackgroundImage::fit` says another `ImageFit`, or nine-sliced with `BackgroundImage::slice` so one small frame skins boxes of any size (the node's `radius` does not apply to a sliced image). One background image per node; no tiling, and no position other than centred.

There is no mipmap chain, but a photo drawn at half its natural size or less is box-filtered down in halving steps, so it does not alias; shrinking large photos first only saves that work, which runs while the frame is drawn, the first time the photo is drawn at that size. A vector image is rasterised at the size it is drawn, also while the frame is drawn, the first time each size is drawn.

An image is drawn smoothly at other sizes, as a photo wants. `Image::smooth(false)` returns a handle that draws each of its pixels as a sharp block instead, for pixel art or a magnified display (the `embedded` example shows its simulated screen that way); it is neither filtered down nor blended when shrunk. A tint and rounded corners apply as before.

## Direction

A window runs left to right or right to left according to `AppOptions::direction` (`DirectionChoice::Auto` follows the OS locale). `Style::direction` overrides it for a subtree: layout mirrors, text aligns to the end side, and directional internals follow. Physical values stay physical: `offset`, transforms, slide effects and floating dock rectangles mean the same pixels in both directions, and so do `margin`, `padding_sides` and `border_sides`: their left is the left edge, as in CSS. `DockZone::Left` and `Right` do not: they are the first and second side of a split, so `DockLayout::move_panel` with `Left` puts the panel on the right in a right-to-left window. The drop indicators and previews of a dock drag, and the panel menu's "Dock left" and "Dock right", are on the sides of the screen they name in both directions: the drag and the menu send the zone that puts the panel there. The drag follows the direction of the dock, `Style::direction` included; the menu follows the window's. `Style::base_direction` forces the base direction of a text paragraph, in labels and in text fields, text areas, code editors and rich editors (every line or block takes it; a text field and a rich editor align to it, a text area and a code editor only order by it).

## Automatic margins

`Style::margin_left_auto()` (stylesheet `margin-left: auto`) gives a child the room left over on its left, which pushes it to the right edge of a left-to-right row: the usual way to put a button at the far end of a toolbar. Margins are physical (see Direction), so in a right-to-left row the far end is the left edge and `margin_right_auto()` is the one that gets a child there; `margin_left_auto()` leaves it beside the child before it. `margin_x_auto()` (`margin: 0 auto`) centres a child across a column, and in a row it takes the room left over on both sides; `margin_y_auto()` centres across a row. A side that is auto ignores its number, and the other sides keep theirs.

## Padding per side

`Style::padding(8.0)` pads all four sides. On a node that holds other nodes (`row`, `column`, `grid`, `container`) `Style::padding_sides(Edges::new(top, right, bottom, left))` pads each side by its own amount instead, and the border still adds to it. A stylesheet takes `padding: 4 8` (vertical, horizontal), three or four numbers in CSS order, and `padding-left` and the like. A label, a button, a field, a scroll view and a list lay out their own content at the one `padding` and ignore `padding_sides`; a button made with `button_with` holds nodes and takes it.

## Border per side

`Style::border_sides(Edges::new(top, right, bottom, left))` gives a node that holds other nodes a border of its own width on each side, drawn in `border_color`. A side of 0 draws nothing, so `Edges::new(0.0, 0.0, 2.0, 0.0)` is an underline. Each side takes room like padding does. In a stylesheet, `border-bottom-width: 2` and the like set one side, the others staying what `border-width` made them (write `border-width` first: one that comes after does not change the sides). The sides are straight lines along the inside of the box: a `radius` rounds the fill but not them, so a rounded outline is the one `border`. A label, a button, a field, a scroll view and a list keep the one `border`, except a button made with `button_with`.

## Radius per corner

`Style::radius_corners(Corners::top(8.0))` gives each corner a radius of its own and replaces `radius`: `Corners::new(top_left, top_right, bottom_right, bottom_left)` is the general form, and `Corners::top` and `Corners::bottom` round two corners and leave the other two square. It is what a header with a fill of its own needs at the top of a rounded card: the header is `Corners::top(8.0)` and the card's body keeps the bottom. A stylesheet takes `radius: 8 8 0 0` (one to four numbers in CSS order, one number being `radius` alone) and `radius-top-left`, `radius-top-right`, `radius-bottom-right` and `radius-bottom-left`, which keep the other corners as they were (write `radius` first: one that comes after sets all four). The corners are physical: the top left stays on the left in a right-to-left window. Radii that do not fit the box are limited as CSS limits them, all four shrinking together, and none is more than half the shorter side.

The fill, a gradient, the border, the focus ring and the error outline follow the four corners. A gradient over corners that differ is a path, which the embedded renderer fills in the colour of its first stop. A shadow, an image and a background image have one radius and take the smallest of the four, so they are round only where every corner is. The clip that holds the children is still a rectangle, as it is under `radius`, and `border_sides` stays straight. A `hover.radius` and the other state radii replace all four corners with one, and a transition eases each corner on its own. A widget that reads `PaintCx::radius` or `NodeRef::radius` gets the smallest.

## Underline and strikethrough

`Style::text_decoration(TextDecoration::Underline)` (stylesheet `text-decoration: underline`) draws a one-pixel rule under a single line of text in its colour, and `LineThrough` (`line-through`) draws it through the middle: a struck-out price, a done item, a hand-made link. It is for a label, a button and the like that do not wrap; text that wraps has none. A link is underlined whatever the style says.

## Reversed flow

`Style::reverse(true)` (stylesheet `reverse: true`) lays a row or a column out from its end, as `flex-direction: row-reverse` and `column-reverse` do: the first child is at the end of the main axis and the others follow back from it, which is the way to put the primary action at the right of a dialog's button row without declaring it last. Only the layout is reversed; Tab still goes in the order the children are declared. `Justify::Start` and `Justify::End` are relative to the main axis, so in a reversed row `End` is the left edge.

## Overlong text

A label, a button, a tab, a menu item and the like that do not wrap end a line that is wider than their box with `…` where the next character would not fit, the way a table cell or a file name is usually shown (`Style::text_overflow`, stylesheet `text-overflow`, is `Ellipsis` by default). Such a node with no `width` or `max_width` of its own is no wider than the box it is in, so in a small window or a narrow pane it shows the `…` instead of running past the edge; where its text fits nothing changes. Give it a width (a fixed one, a percentage, or a column that stretches it) for a box of its own. The text is cut between characters that belong together and measured the way the layout measures it, it follows the box when the window is resized, and the name a screen reader reads, and what a selection copies, is still all of it. `TextOverflow::Clip` keeps the whole line, as wide as its text, cut at the edge of whatever clips it. Text that wraps is not affected.

A file path says most at its end. `Label::new(path).cut(TextCut::Start)` keeps the end of the line and starts it with `…`; `TextCut::End`, the default, is the line described above. In right-to-left text the start is the logical start of the string. A label that wraps or has `TextOverflow::Clip` ignores the cut. A selectable label cut at the start selects and copies from the whole text, and its `…` stands for the hidden part; assistive technology gets its whole text as the name, but no character positions within it. For text you paint yourself, see [Text](text.md#cutting-text-you-paint).

## Shielding what is underneath

A container is transparent to the pointer: only widgets that take a press, a key or a drag are hit, so a card, a panel or a floating toolbar drawn over a button leaves the button clickable through it. In a browser a box under the pointer takes it. `Style::blocks_pointer(true)` (stylesheet `blocks-pointer: true`) makes a node do that: a click or a hover on it does not reach what is under it, and it is what `hovered` reports there. What is inside it still takes the pointer first. Popovers, dialogs and menus already shield what they cover.

## Sharing space: grow, shrink and basis

`grow` and `shrink` start from the size a child has along the row (or column): its `width`, or its content. Two children with `grow(1.0)` share what is left after their own sizes, so a child with more in it ends up wider. For equal shares whatever the content, as `flex: 1` gives on the web, use `Style::flex(1.0)` (stylesheet `flex: 1`): it grows by that factor, shrinks, and starts from a `basis` of 0. `Style::basis(Length::Px(120.0))` (stylesheet `basis: 120`) is the size to start from when you want one of your own, and it wins over `width`. Children of `Style::flex(1.0)` and `Style::flex(2.0)` split a row one to two.

`ui.spacer(Style::default().grow(1.0))` between two children of a row pushes the second to the far end, as a toolbar's last buttons are; `ui.spacer(Style::default().width(Length::Px(8.0)))` is a fixed gap. A spacer draws nothing, takes no input and is not reported to assistive technology, which is why it is better than an empty label.

## Coming from CSS

glassmere's defaults are not CSS's: `Style::default()` has a `gap` of 12, children that do not shrink (`shrink` 0) and that keep their own size across the container (`align_items` start). `Style::web()` is a style with CSS's flex defaults instead: no gap, `shrink` 1 and `align_items` stretch. `ui.row(Style::web().width(Length::Px(200.0)), |ui| ..)` lays three children of `Style::web().width(Length::Px(100.0))` out 66.67 px each, touching, as a browser does. Give a child `Style::web()` or `.shrink(1.0)` for it to give way, since shrinking is a property of the child. `Style::default()` keeps its own values.

## Fonts the application ships

`font_family` names a family the system has installed, or one the application ships in `AppOptions::fonts`, which looks the same on every system:

```rust
AppOptions {
    fonts: vec![Font::from_static(include_bytes!("../assets/Inter.ttf"))],
    ..AppOptions::default()
}
```

A style then names it like an installed family, with `Style::font_family(FontFamily::Named("Inter".into()))` or `font-family: "Inter"` in a stylesheet; on the root it sets the font for the whole window. The fonts are loaded once, when the first window opens, and every window shares them. Ship each weight and style you use: a file with only the regular weight leaves a bold label to another family. A `.ttc` collection adds every face in it, and bytes that are not a font file are reported (as a `tracing` warning when a subscriber collects it, on standard error otherwise) and skipped. `examples/theming.rs` shows it.

## Text alignment

`Style::text_align(TextAlign::Center)` (stylesheet `text-align: center`) sets where text sits in a box wider than it. For wrapped text the shaper aligns every line between the edges (`Start`, `Center`, `End`, or `Justify`, which stretches the spaces of every line but the last), so a selection and the caret follow the drawn text. A single line sits at the start, the middle or the end of its box, so a right-aligned number in a fixed-width cell is `text_align(TextAlign::End)`. It is inherited, like the font: set it on a column and every label in it takes it, and a label's own value wins. It follows the reading direction: `Start` is the left edge in a left-to-right window and the right edge in a right-to-left one, and `End` the other. Without it text is where it was, or where `justify_content` puts a single line.

Across a box taller than its line, a control centres the line: a button, a combo box, a menu button, a tab, a check box and a single-line field do, so `Style { height: Length::Px(80.0), ..Style::button() }` has its label in the middle. `Style::align_content(Justify::Start)` (stylesheet `align-content: start`) puts it at the top again and `Justify::End` at the bottom; `Style::align_items(Align::End)` still puts a control's line at the bottom as before. A label and a link are text, not controls, and stay at the top unless `align_content` or `align_items` says otherwise, and a text area always starts at the top. A box as tall as its line, or shorter, does not move it, so the start of the text stays visible.

## Line height and letter spacing

`Style::line_height(1.6)` (stylesheet `line-height: 1.6`) sets the height of a line as a multiple of the font size, `1.4` unless set. Unlike CSS it takes only a multiple, not a length. `Style::letter_spacing(0.5)` (stylesheet `letter-spacing: 0.5`) adds pixels after every character; a negative value tightens. Both are inherited like the font, so set them on a column and every label inside takes them. Text areas and code editors keep their fixed line pitch.

## Hiding without reflowing

`Style::hidden(true)` (stylesheet `visibility: hidden`) keeps a node and its subtree where they are in the layout but draws nothing, takes no pointer or keyboard focus (Tab skips it) and leaves it out of the accessibility tree. Use it for a control that comes and goes while its neighbours stay put. To remove the space too, do not declare the node, which is `display: none`. Unlike CSS, a child of a hidden node cannot be made visible again.

## Overflow

A box cuts what is inside it at its edge, so a child larger than its parent shows only where the parent is, and the cut part cannot be clicked. `Style::unclipped(true)` (stylesheet `overflow: visible`) lifts that for a row, column, container or grid: its children are drawn and hit past its edge, still under the clip of whatever clips above it. A scroll view, a list, a tab strip, a popup and a popover always clip. While a window has an unclipped node, finding what is under the pointer searches the whole tree instead of skipping what a clip rules out, so use it for a few boxes, not for every one. A group opacity set on the unclipped node composites what hangs over it too, in an offscreen layer as big as the window, which costs more than a layer of the box; a transform moves it with the box (tested for a translation).

### Fading at the edges

`Style::scroll_fade(ScrollFade::new(color, 40.0))` (stylesheet `scroll-fade: 40 #222222`, or `none`) lets what a scroll view, a list or a text area scrolls fade into `color` over the last 40 logical pixels before each edge that hides more of it, so that it is plain where there is something left to scroll to, and that what stands beside the view is not part of it. Give it the colour of the view's own background, or of what is behind a view that has none: the fade is a ramp of that colour over the content, not transparency, so over a picture or a gradient it shows.

An edge with nothing past it has no fade, and it comes and goes with the first and the last pixels that are hidden. It is at most half of the view long, stays inside the border and the rounded corners, lies under the scrollbar, takes no room and lets the pointer through. What gets the focus or is scrolled into view stops clear of it, as with `scroll-padding` in CSS. It follows the axis that scrolls, and the direction. A tab strip has shades of its own and ignores it.

## Pinning to a corner

`Style::offset(x, y)` takes a node out of flow and puts its top-left corner at that place in its parent. `Style::offset_end(right, bottom)` does the same from the bottom-right corner, so a badge or a floating button stays in the corner whatever size its parent has. With both, the node is pinned on both sides, and one with no `width` or `height` stretches between them, as `left`, `right`, `top` and `bottom` together do in CSS. The edges are physical: the right edge is on the right in a right-to-left window too. The parent needs a size of its own, as the node no longer gives it one.

## Stacking

Overlapping siblings (nodes placed with `Style::offset`, or pushed over each other by a negative `margin`) are painted in the order they are declared, the last on top, and a click reaches the one on top. `Style::z_index(n)` (stylesheet `z-index: n`) changes that: a higher value is painted later and hit first, a lower one, negative or not, goes under. Siblings with the same value keep their declaration order. Layout and the Tab order still follow the declaration order.

It orders the children of one parent. Each parent is a stack of its own, so a child never goes over or under a node outside its parent. To put something above the whole window, use a `popover` or a `dialog`.
